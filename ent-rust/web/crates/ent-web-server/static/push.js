// Notifications de ce navigateur : bouton [data-push-activer] (abonnement Web Push, puis inscription au serveur).
(function () {
  if (window.__entPush) return;
  window.__entPush = true;

  function dire(bouton, texte) {
    var etat = bouton.parentElement && bouton.parentElement.querySelector('[data-push-etat]');
    if (etat) etat.textContent = texte;
  }
  function octets(b64) {
    var s = atob((b64 + '==='.slice((b64.length + 3) % 4)).replace(/-/g, '+').replace(/_/g, '/'));
    var o = new Uint8Array(s.length);
    for (var i = 0; i < s.length; i++) o[i] = s.charCodeAt(i);
    return o;
  }
  function texte(tampon) {
    return btoa(String.fromCharCode.apply(null, new Uint8Array(tampon)))
      .replace(/\+/g, '-').replace(/\//g, '_').replace(/=+$/, '');
  }

  async function activer(bouton) {
    if (!('serviceWorker' in navigator) || !('PushManager' in window)) {
      return dire(bouton, 'Ce navigateur ne sait pas afficher ces notifications.');
    }
    var r = await fetch('/web/api/devices/push/web-cle', { credentials: 'same-origin' });
    var cle = r.ok ? (await r.json()).cle_publique : null;
    if (!cle) return dire(bouton, 'Les notifications de navigateur ne sont pas encore activées sur ce serveur.');
    if ((await Notification.requestPermission()) !== 'granted') {
      return dire(bouton, 'Notifications refusées par le navigateur.');
    }
    await navigator.serviceWorker.register('/web/push-sw.js', { scope: '/web/' });
    var sw = await navigator.serviceWorker.ready;
    var abo = await sw.pushManager.subscribe({ userVisibleOnly: true, applicationServerKey: octets(cle) });
    var env = await fetch('/web/api/devices/push', {
      method: 'POST',
      credentials: 'same-origin',
      headers: { 'content-type': 'application/json', 'x-ent-csrf': '1' },
      body: JSON.stringify({
        platform: 'web',
        token: abo.endpoint,
        web_p256dh: texte(abo.getKey('p256dh')),
        web_auth: texte(abo.getKey('auth'))
      })
    });
    dire(bouton, env.ok ? 'Ce navigateur vous préviendra, même ENT fermé.' : 'Inscription refusée par le serveur.');
  }

  document.addEventListener('click', function (ev) {
    var bouton = ev.target.closest && ev.target.closest('[data-push-activer]');
    if (bouton) activer(bouton).catch(function () { dire(bouton, 'Activation impossible pour le moment.'); });
  });
})();
