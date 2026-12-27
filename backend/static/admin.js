'use strict';
// Toutes les données sont insérées avec textContent : aucune injection HTML possible.
const $ = (id) => document.getElementById(id);
let token = null;
let refreshToken = null;
let challenge = null;

function el(tag, text, attrs = {}) {
  const node = document.createElement(tag);
  if (text !== null && text !== undefined) node.textContent = String(text);
  for (const [k, v] of Object.entries(attrs)) node.setAttribute(k, v);
  return node;
}

function deviceId() {
  let id = null;
  try { id = localStorage.getItem('device'); } catch (_) { /* stockage indisponible */ }
  if (!id) {
    id = 'admin-' + crypto.randomUUID();
    try { localStorage.setItem('device', id); } catch (_) { /* idem */ }
  }
  return id;
}

async function request(method, path, body, retry = true) {
  const headers = {};
  if (body) headers['content-type'] = 'application/json';
  if (token) headers.authorization = 'Bearer ' + token;
  const res = await fetch('/api/v1' + path, { method, headers, body: body ? JSON.stringify(body) : undefined });
  if (res.status === 401 && retry && refreshToken) {
    const r = await fetch('/api/v1/auth/refresh', { method: 'POST', headers: { 'content-type': 'application/json' }, body: JSON.stringify({ refresh_token: refreshToken }) });
    if (r.ok) {
      ({ access_token: token, refresh_token: refreshToken } = await r.json());
      return request(method, path, body, false);
    }
    location.reload();
  }
  const data = res.status === 204 ? null : await res.json().catch(() => null);
  if (!res.ok) {
    const error = new Error(data?.error?.message || 'Erreur ' + res.status);
    error.code = data?.error?.code;
    throw error;
  }
  return data;
}

$('login-form').addEventListener('submit', async (event) => {
  event.preventDefault();
  const message = $('login-message');
  message.textContent = '';
  const phone = $('phone').value;
  const body = { phone, pin: $('pin').value, device: { uid: deviceId(), name: 'Console web', platform: 'web' } };
  try {
    if (challenge) {
      const v = await request('POST', '/auth/otp/verify', { challenge_id: challenge, phone, purpose: 'device', code: $('otp').value });
      body.verification_token = v.verification_token;
    }
    const session = await request('POST', '/auth/login', body);
    if (session.role !== 'admin') throw new Error("Ce compte n'est pas administrateur.");
    token = session.access_token;
    refreshToken = session.refresh_token;
    $('pin').value = '';
    $('login').hidden = true;
    $('console').hidden = false;
    show(0);
  } catch (error) {
    if (error.code === 'device_verification_required') {
      const otp = await request('POST', '/auth/otp/request', { phone, purpose: 'device' });
      challenge = otp.challenge_id;
      $('otp-row').hidden = false;
      if (otp.dev_code) $('otp').value = otp.dev_code;
    }
    message.textContent = error.message;
  }
});

const xof = (n) => new Intl.NumberFormat('fr-SN').format(n) + ' F CFA';
const date = (s) => new Date(s).toLocaleString('fr-SN', { dateStyle: 'short', timeStyle: 'short' });
const money = (v) => ({ text: xof(v), num: true });
const LABELS = { draft: 'Brouillon', pending: 'En attente', active: 'Actif', suspended: 'Suspendu', closed: 'Clôturé', cancelled: 'Annulé', deactivated: 'Désactivé', succeeded: 'Réussi', failed: 'Échoué', expired: 'Expiré', refunded: 'Remboursé', review: 'À rembourser', open: 'Ouvert', mediation: 'Médiation', arbitration: 'Arbitrage', resolved: 'Fondé', rejected: 'Rejeté', user: 'Membre', arbiter: 'Arbitre', admin: 'Administrateur' };
const label = (v) => LABELS[v] ?? v;

function table(columns, rows) {
  const t = el('table');
  const head = t.createTHead().insertRow();
  columns.forEach(([label]) => head.append(el('th', label)));
  const body = t.createTBody();
  for (const row of rows) {
    const tr = body.insertRow();
    for (const [, render] of columns) {
      const value = render(row);
      const td = tr.insertCell();
      if (Array.isArray(value)) {
        const box = el('div', null, { class: 'row' });
        value.forEach((v) => box.append(v));
        td.append(box);
      } else if (value && value.num) {
        td.className = 'num';
        td.textContent = value.text;
      } else {
        td.textContent = value ?? '—';
      }
    }
  }
  if (!rows.length) body.insertRow().append(el('td', 'Aucun élément.', { colspan: columns.length }));
  const wrap = el('div', null, { class: 'scroll' });
  wrap.append(t);
  return wrap;
}

function action(label, run, kind = 'quiet') {
  const button = el('button', label, { type: 'button', class: kind });
  button.addEventListener('click', async () => {
    button.disabled = true;
    try {
      if ((await run()) !== false) await show(current);
    } catch (error) {
      $('message').textContent = error.message;
      button.disabled = false;
    }
  });
  return button;
}

const confirmThen = (question, run) => () => (confirm(question) ? run() : false);
let search = '';
const query = () => (search ? '?search=' + encodeURIComponent(search) : '');

const views = [
  ['Vue d’ensemble', false, async () => {
    const [s, r] = await Promise.all([request('GET', '/admin/stats'), request('GET', '/admin/reconciliation')]);
    const stats = el('div', null, { class: 'stats' });
    for (const [label, value] of [['Utilisateurs', s.users], ['Tontines actives', s.active_tontines], ['Cotisations encaissées', xof(s.contributions_collected)], ['Paiements à rembourser', s.payments_to_review], ['Litiges ouverts', s.open_disputes], ['Signalements', s.open_reports]]) {
      const box = el('div', null, { class: 'stat' });
      box.append(el('b', value), el('span', label));
      stats.append(box);
    }
    const title = el('h3', r.ok ? 'Rapprochement comptable : conforme' : 'Rapprochement comptable : anomalies détectées');
    const checks = table([['Contrôle', (c) => c.name], ['Anomalies', (c) => ({ text: c.anomalies, num: true })]], r.checks);
    const jobs = action('Lancer les rappels du jour', async () => { await request('POST', '/admin/jobs/reminders'); });
    return [stats, title, checks, jobs];
  }],
  ['Utilisateurs', true, async () => [table([
    ['Nom', (u) => u.full_name], ['Téléphone', (u) => u.phone], ['Rôle', (u) => label(u.role)], ['Statut', (u) => label(u.status)], ['Inscrit', (u) => date(u.created_at)],
    ['Actions', (u) => [
      u.status === 'active'
        ? action('Suspendre', confirmThen('Suspendre ce compte ?', () => request('PATCH', '/admin/users/' + u.id, { status: 'suspended' })), 'danger')
        : action('Réactiver', () => request('PATCH', '/admin/users/' + u.id, { status: 'active' })),
      u.role === 'user'
        ? action('Nommer arbitre', confirmThen('Nommer cette personne arbitre ?', () => request('PATCH', '/admin/users/' + u.id, { role: 'arbiter' })))
        : action('Retirer le rôle', confirmThen('Retirer ce rôle ?', () => request('PATCH', '/admin/users/' + u.id, { role: 'user' }))),
    ]],
  ], await request('GET', '/admin/users' + query()))]],
  ['Tontines', true, async () => [table([
    ['Groupe', (t) => t.name], ['Organisateur', (t) => t.organizer_name], ['Cotisation', (t) => money(t.contribution_amount)], ['Membres', (t) => ({ text: t.members, num: true })], ['Statut', (t) => label(t.status)],
    ['Actions', (t) => (t.status === 'active'
      ? [action('Suspendre', confirmThen('Suspendre cette tontine ?', () => request('POST', `/tontines/${t.id}/suspend`)), 'danger')]
      : t.status === 'suspended' ? [action('Reprendre', () => request('POST', `/tontines/${t.id}/resume`))] : [])],
  ], await request('GET', '/admin/tontines' + query()))]],
  ['Paiements', true, async () => [table([
    ['Date', (p) => date(p.created_at)], ['Groupe', (p) => p.tontine_name], ['Payeur', (p) => p.payer_name], ['Montant', (p) => money(p.amount)], ['Statut', (p) => label(p.status)],
    ['Actions', (p) => (['succeeded', 'review'].includes(p.status)
      ? [action('Rembourser', confirmThen('Passer une écriture de remboursement ?', () => request('POST', `/admin/payments/${p.id}/refund`)), 'danger')] : [])],
  ], await request('GET', '/admin/payments' + query()))]],
  ['Litiges', false, async () => [table([
    ['Ouvert le', (d) => date(d.created_at)], ['Groupe', (d) => d.tontine_name], ['Objet', (d) => `${d.title} — ${d.description}`], ['Par', (d) => d.opened_by_name], ['Statut', (d) => label(d.status)], ['Décision', (d) => d.decision],
    ['Actions', (d) => (['resolved', 'rejected'].includes(d.status) ? [] : [
      action('Prendre en charge', () => request('POST', `/disputes/${d.id}/take`)),
      action('Trancher', async () => {
        const reason = prompt('Décision motivée (20 caractères minimum)');
        if (!reason) return false;
        const founded = confirm('Le grief est-il fondé ? OK = fondé, Annuler = rejeté');
        const fault = founded && confirm('Confirmer un manquement du membre mis en cause (affecte sa réputation) ?');
        await request('POST', `/disputes/${d.id}/decision`, { outcome: founded ? 'resolved' : 'rejected', reason, fault_confirmed: fault });
      }),
    ])],
  ], await request('GET', '/disputes'))]],
  ['Signalements', false, async () => [table([
    ['Date', (r) => date(r.created_at)], ['Groupe', (r) => r.tontine_name], ['Signalé par', (r) => r.reporter_name], ['Motif', (r) => r.reason], ['Suite donnée', (r) => r.resolution],
    ['Actions', (r) => (r.status === 'open' ? [action('Clore', async () => {
      const reason = prompt('Suite donnée (10 caractères minimum)');
      if (!reason) return false;
      await request('POST', `/admin/reports/${r.id}/close`, { reason });
    })] : [])],
  ], await request('GET', '/admin/reports'))]],
  ['Journal d’audit', true, async () => [table([
    ['Date', (a) => date(a.created_at)], ['Action', (a) => a.action], ['Objet', (a) => `${a.entity} ${a.entity_id ?? ''}`], ['Auteur', (a) => a.actor_id ?? 'système'], ['Détails', (a) => JSON.stringify(a.metadata)],
  ], await request('GET', '/admin/audit' + query()))]],
  ['Paramètres', false, async () => [table([
    ['Paramètre', (s) => ({ max_contribution_amount: 'Cotisation maximale (F CFA)', registrations_open: 'Inscriptions ouvertes (1 oui, 0 non)' })[s.key] ?? s.key],
    ['Valeur', (s) => ({ text: s.value, num: true })],
    ['Actions', (s) => [action('Modifier', async () => {
      const value = prompt('Nouvelle valeur', s.value);
      if (value === null) return false;
      await request('PUT', '/admin/settings/' + s.key, { value: Number(value) });
    })]],
  ], await request('GET', '/admin/settings'))]],
];

let current = 0;
let sequence = 0;
async function show(index) {
  const ticket = ++sequence;
  if (index !== current) search = '';
  current = index;
  const [title, searchable, render] = views[index];
  $('tabs').replaceChildren(...views.map(([name], i) => {
    const b = el('button', name, { type: 'button', ...(i === index ? { 'aria-current': 'page' } : {}) });
    b.addEventListener('click', () => show(i));
    return b;
  }));
  $('title').textContent = title;
  $('tools').replaceChildren();
  if (searchable) {
    const input = el('input', null, { type: 'search', placeholder: 'Rechercher…', 'aria-label': 'Rechercher' });
    input.value = search;
    input.addEventListener('change', () => { search = input.value.trim(); show(index); });
    $('tools').append(input);
  }
  $('message').textContent = '';
  // Jamais les données d'une autre section sous ce titre, ni une réponse arrivée en retard.
  $('content').replaceChildren(el('p', 'Chargement…'));
  try {
    const nodes = await render();
    if (ticket === sequence) $('content').replaceChildren(...nodes);
  } catch (error) {
    if (ticket !== sequence) return;
    $('content').replaceChildren();
    $('message').textContent = error.message;
  }
}
