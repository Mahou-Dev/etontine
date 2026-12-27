import 'package:flutter/material.dart';

import 'tokens.dart';

ThemeData buildTheme() {
  const scheme = ColorScheme.light(
    primary: Palette.forest,
    onPrimary: Palette.white,
    secondary: Palette.gold,
    onSecondary: Palette.ink,
    surface: Palette.ivory,
    onSurface: Palette.ink,
    error: Palette.danger,
    onError: Palette.white,
    outline: Palette.line,
  );
  OutlineInputBorder border(Color c, [double w = 1]) => OutlineInputBorder(
    borderRadius: Radii.m,
    borderSide: BorderSide(color: c, width: w),
  );
  return ThemeData(
    useMaterial3: true,
    colorScheme: scheme,
    fontFamily: 'Figtree',
    scaffoldBackgroundColor: Palette.ivory,
    splashFactory: InkSparkle.splashFactory,
    appBarTheme: const AppBarTheme(
      backgroundColor: Palette.ivory,
      foregroundColor: Palette.ink,
      elevation: 0,
      scrolledUnderElevation: 0,
      centerTitle: false,
      titleTextStyle: Typo.section,
    ),
    textTheme: const TextTheme(
      bodyLarge: Typo.body,
      bodyMedium: Typo.body,
      titleMedium: Typo.strong,
    ),
    inputDecorationTheme: InputDecorationTheme(
      filled: true,
      fillColor: Palette.white,
      contentPadding: const EdgeInsets.symmetric(
        horizontal: Space.m,
        vertical: Space.m,
      ),
      border: border(Palette.line),
      enabledBorder: border(Palette.line),
      focusedBorder: border(Palette.forest, 2),
      errorBorder: border(Palette.danger),
      focusedErrorBorder: border(Palette.danger, 2),
      errorMaxLines: 3,
      helperMaxLines: 3,
    ),
    bottomSheetTheme: const BottomSheetThemeData(
      backgroundColor: Palette.ivory,
      showDragHandle: true,
      shape: RoundedRectangleBorder(
        borderRadius: BorderRadius.vertical(top: Radius.circular(24)),
      ),
    ),
    dialogTheme: const DialogThemeData(
      backgroundColor: Palette.white,
      shape: RoundedRectangleBorder(borderRadius: Radii.l),
      titleTextStyle: Typo.section,
      contentTextStyle: Typo.body,
    ),
    snackBarTheme: const SnackBarThemeData(
      behavior: SnackBarBehavior.floating,
      backgroundColor: Palette.ink,
      contentTextStyle: TextStyle(
        fontFamily: 'Figtree',
        fontSize: 14,
        color: Palette.white,
      ),
      shape: RoundedRectangleBorder(borderRadius: Radii.m),
    ),
    dividerTheme: const DividerThemeData(
      color: Palette.line,
      thickness: 1,
      space: 1,
    ),
  );
}
