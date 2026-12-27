import 'dart:async';
import 'dart:convert';
import 'dart:typed_data';

import 'package:dio/dio.dart';

import '../domain/failure.dart';
import 'secret_store.dart';
import 'session_store.dart';

/// Une réponse, éventuellement relue du cache faute de réseau.
/// Les données issues du cache sont consultatives : aucune action financière
/// ne doit s'appuyer dessus.
class Cached<T> {
  const Cached(this.value, {this.staleSince});
  final T value;
  final DateTime? staleSince;
  bool get offline => staleSince != null;

  Cached<R> map<R>(R Function(T) f) => Cached(f(value), staleSince: staleSince);
}

const _maxCacheChars = 100000;

class ApiClient {
  ApiClient({
    required String baseUrl,
    required this.session,
    required this.secrets,
    required this.onSessionExpired,
    HttpClientAdapter? adapter,
  }) {
    final options = BaseOptions(
      baseUrl: '$baseUrl/api/v1',
      connectTimeout: const Duration(seconds: 12),
      receiveTimeout: const Duration(seconds: 25),
      sendTimeout: const Duration(seconds: 60),
    );
    _dio = Dio(options);
    _refreshDio = Dio(options);
    if (adapter != null) {
      _dio.httpClientAdapter = adapter;
      _refreshDio.httpClientAdapter = adapter;
    }
    _dio.interceptors.add(
      InterceptorsWrapper(onRequest: _attachToken, onError: _onError),
    );
  }

  final SessionStore session;
  final SecretStore secrets;
  final void Function() onSessionExpired;
  late final Dio _dio;
  late final Dio _refreshDio;
  Future<bool>? _refreshing;

  void _attachToken(RequestOptions o, RequestInterceptorHandler handler) {
    final token = session.current?.accessToken;
    if (token != null) o.headers['Authorization'] = 'Bearer $token';
    handler.next(o);
  }

  Future<void> _onError(DioException e, ErrorInterceptorHandler handler) async {
    final request = e.requestOptions;
    final renewable =
        e.response?.statusCode == 401 &&
        session.current != null &&
        request.extra['retried'] != true &&
        !request.path.startsWith('/auth/login') &&
        !request.path.startsWith('/auth/refresh');
    if (!renewable) return handler.next(e);

    final usedToken = request.headers['Authorization'];
    // Un autre appel a peut-être déjà renouvelé le jeton : ne pas rejouer le
    // jeton de rafraîchissement, le serveur révoquerait la session.
    if (usedToken == 'Bearer ${session.current!.accessToken}') {
      try {
        if (!await _refresh()) return handler.next(e);
      } on DioException catch (refreshError) {
        return handler.next(refreshError);
      }
    }
    if (session.current == null) return handler.next(e);
    request.extra['retried'] = true;
    final data = request.data;
    if (data is FormData) request.data = data.clone();
    try {
      handler.resolve(await _dio.fetch<dynamic>(request));
    } on DioException catch (retryError) {
      handler.next(retryError);
    }
  }

  /// Un seul renouvellement à la fois, partagé par tous les appels en attente.
  Future<bool> _refresh() =>
      _refreshing ??= _doRefresh().whenComplete(() => _refreshing = null);

  Future<bool> _doRefresh() async {
    final current = session.current;
    if (current == null) return false;
    try {
      final r = await _refreshDio.post<Map<String, dynamic>>(
        '/auth/refresh',
        data: {'refresh_token': current.refreshToken},
      );
      // Une déconnexion a pu intervenir pendant l'appel.
      if (session.current == null) return false;
      await session.save(Session.fromJson(r.data!));
      return true;
    } on DioException catch (e) {
      final status = e.response?.statusCode;
      if (status == 401 || status == 403) {
        await session.clear();
        onSessionExpired();
        return false;
      }
      rethrow; // Réseau coupé : la session reste valable.
    }
  }

  Failure _failure(DioException e) {
    final data = e.response?.data;
    if (data is Map && data['error'] is Map) {
      final error = data['error'] as Map;
      return Failure('${error['code']}', '${error['message']}');
    }
    if (e.response == null) return const Failure.network();
    return const Failure(
      'server',
      'Le service est momentanément indisponible. Réessayez.',
    );
  }

  Future<T> _run<T>(Future<Response<dynamic>> Function() call) async {
    try {
      final r = await call();
      return r.data as T;
    } on DioException catch (e) {
      throw _failure(e);
    }
  }

  Future<T> get<T>(String path, {Map<String, dynamic>? query}) =>
      _run(() => _dio.get<dynamic>(path, queryParameters: query));

  /// Lecture avec repli sur la dernière réponse connue en cas de coupure.
  Future<Cached<T>> getCached<T>(
    String path, {
    Map<String, dynamic>? query,
  }) async {
    final owner = session.current?.userId;
    final key = 'cache:$owner:$path?${query == null ? '' : jsonEncode(query)}';
    try {
      final value = await get<T>(path, query: query);
      final encoded = jsonEncode({
        'at': DateTime.now().toIso8601String(),
        'data': value,
      });
      if (encoded.length <= _maxCacheChars &&
          session.current?.userId == owner) {
        await secrets.write(key, encoded);
      }
      return Cached(value);
    } on Failure catch (f) {
      if (!f.isNetwork) rethrow;
      final raw = await secrets.read(key);
      if (raw == null) rethrow;
      final j = jsonDecode(raw) as Map<String, dynamic>;
      return Cached(
        j['data'] as T,
        staleSince: DateTime.parse(j['at'] as String),
      );
    }
  }

  Future<T> post<T>(
    String path, {
    Object? data,
    Map<String, String>? headers,
  }) => _run(
    () => _dio.post<dynamic>(
      path,
      data: data,
      options: Options(headers: headers),
    ),
  );

  Future<T> put<T>(String path, {Object? data}) =>
      _run(() => _dio.put<dynamic>(path, data: data));

  Future<T> patch<T>(String path, {Object? data}) =>
      _run(() => _dio.patch<dynamic>(path, data: data));

  Future<T> delete<T>(String path) => _run(() => _dio.delete<dynamic>(path));

  Future<Uint8List> getBytes(String path) async {
    try {
      final r = await _dio.get<List<int>>(
        path,
        options: Options(responseType: ResponseType.bytes),
      );
      return Uint8List.fromList(r.data!);
    } on DioException catch (e) {
      throw _failure(e);
    }
  }
}
