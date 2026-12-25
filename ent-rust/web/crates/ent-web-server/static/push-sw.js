// Service worker des notifications : affiche le texte (neutre) reçu et ouvre l'ENT au clic.
self.addEventListener('push', function (event) {
  var d = {};
  try { d = event.data ? event.data.json() : {}; } catch (e) { d = {}; }
  event.waitUntil(self.registration.showNotification(d.title || 'ScolIA', { body: d.body || '' }));
});
self.addEventListener('notificationclick', function (event) {
  event.notification.close();
  event.waitUntil(
    self.clients.matchAll({ type: 'window', includeUncontrolled: true }).then(function (liste) {
      for (var i = 0; i < liste.length; i++) if ('focus' in liste[i]) return liste[i].focus();
      return self.clients.openWindow('/web/mes-notifications');
    })
  );
});
