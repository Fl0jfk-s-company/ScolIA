/* Îlot média de la visio (socle 33) : la seule partie en JavaScript de l'ENT web (exception à D-002, D-343).
 *
 * Il ne connaît ni l'ENT, ni ses données, ni ses routes : on lui donne l'adresse du serveur média, un jeton et un
 * conteneur. Le jeton est passé au client LiveKit et n'est ni gardé ici, ni écrit, ni journalisé. Le paquet
 * `livekit-client` (Apache-2.0, version figée, empreinte vérifiée par le navigateur) vient de notre origine et n'est
 * chargé qu'à l'entrée dans une salle.
 */
(function () {
  "use strict";
  var PAQUET = "/web/visio-lib/livekit-client-2.26.3.js";
  var EMPREINTE = "sha384-g+JnYDMRw2v8aUuqGfwPsYxX6Zm+G0OyBebeLZJV60vNdvpbiNvrywpMOVpM5j0b";

  var salle = null;          // Room LiveKit en cours
  var essai = null;          // flux de l'essai du matériel
  var audio = null;          // AudioContext du niveau du micro
  var minuterie = null;
  var generation = 0;        // toute sortie invalide les opérations en cours
  var generationEssai = 0;
  var etat = { etat: "ferme", micro: false, camera: false, partage: false, audio_bloque: false, erreur: "" };
  var chargement = null;

  function charger() {
    if (window.LivekitClient) return Promise.resolve(window.LivekitClient);
    if (chargement) return chargement;
    chargement = new Promise(function (ok, ko) {
      var s = document.createElement("script");
      s.src = PAQUET;
      s.integrity = EMPREINTE;
      s.onload = function () { ok(window.LivekitClient); };
      s.onerror = function () { chargement = null; s.remove(); ko(new Error("paquet")); };
      document.head.appendChild(s);
    });
    return chargement;
  }

  function code(e) {
    var n = e && e.name;
    if (n === "NotAllowedError" || n === "SecurityError") return "refuse";
    if (n === "NotFoundError" || n === "OverconstrainedError") return "absent";
    if (n === "NotReadableError") return "occupe";
    return "autre";
  }

  function arreterEssai() {
    generationEssai++;
    if (minuterie) { clearInterval(minuterie); minuterie = null; }
    if (audio) { audio.close().catch(function () {}); audio = null; }
    if (essai) { essai.getTracks().forEach(function (t) { t.stop(); }); essai = null; }
    var v = document.getElementById("visio-essai-video");
    if (v) v.srcObject = null;
    var n = document.getElementById("visio-essai-niveau");
    if (n) n.value = 0;
  }

  /* Essai du matériel : rien ne quitte l'appareil. Rend "" ou un code d'erreur. */
  function essayer(camera, micro) {
    arreterEssai();
    var moi = generationEssai;
    if (!camera && !micro) return Promise.resolve("");
    if (!navigator.mediaDevices || !navigator.mediaDevices.getUserMedia) return Promise.resolve("indisponible");
    return navigator.mediaDevices.getUserMedia({ video: camera, audio: micro }).then(function (flux) {
      if (moi !== generationEssai) { flux.getTracks().forEach(function (t) { t.stop(); }); return ""; }
      essai = flux;
      var v = document.getElementById("visio-essai-video");
      if (v && camera) { v.srcObject = flux; v.play().catch(function () {}); }
      var n = document.getElementById("visio-essai-niveau");
      var Contexte = window.AudioContext || window.webkitAudioContext;
      if (n && micro && Contexte) {
        audio = new Contexte();
        var analyse = audio.createAnalyser();
        analyse.fftSize = 512;
        audio.createMediaStreamSource(flux).connect(analyse);
        var mesures = new Uint8Array(analyse.fftSize);
        minuterie = setInterval(function () {
          analyse.getByteTimeDomainData(mesures);
          var max = 0;
          for (var i = 0; i < mesures.length; i++) max = Math.max(max, Math.abs(mesures[i] - 128));
          n.value = Math.min(100, Math.round(max / 128 * 200));
        }, 100);
      }
      return "";
    }, code);
  }

  function scene() { return document.getElementById("visio-scene"); }

  function vider() {
    var c = scene();
    if (c) c.textContent = "";
  }

  function fermer() {
    generation++;
    var s = salle;
    salle = null;
    if (s) s.disconnect().catch(function () {});
    vider();
    etat = { etat: "ferme", micro: false, camera: false, partage: false, audio_bloque: false, erreur: "" };
  }

  function placer(piste, identite) {
    var c = scene();
    if (!c) return;
    var el = piste.attach();
    el.dataset.identite = identite;
    if (piste.kind === "video") el.className = "visio-video";
    c.appendChild(el);
  }

  function retirer(piste) {
    piste.detach().forEach(function (el) { el.remove(); });
  }

  /* Rejoint le serveur média. Ne rejette jamais : l'état dit ce qui s'est passé. */
  function connecter(url, jeton, micro, camera) {
    fermer();
    var moi = generation;
    etat.etat = "connexion";
    return charger().then(function (lk) {
      if (moi !== generation) return;
      if (lk.setLogLevel) lk.setLogLevel("silent");
      var s = new lk.Room({ adaptiveStream: true, dynacast: true });
      salle = s;
      s.on(lk.RoomEvent.TrackSubscribed, function (piste, pub, p) { placer(piste, p.identity); });
      s.on(lk.RoomEvent.TrackUnsubscribed, retirer);
      s.on(lk.RoomEvent.LocalTrackPublished, function (pub) {
        if (pub.track && pub.track.kind === "video") placer(pub.track, "moi");
      });
      s.on(lk.RoomEvent.LocalTrackUnpublished, function (pub) { if (pub.track) retirer(pub.track); });
      s.on(lk.RoomEvent.AudioPlaybackStatusChanged, function () { etat.audio_bloque = !s.canPlaybackAudio; });
      s.on(lk.RoomEvent.Disconnected, function () {
        if (moi === generation && etat.etat === "connecte") { etat.etat = "perdu"; vider(); }
      });
      return s.connect(url, jeton).then(function () {
        jeton = null;
        if (moi !== generation) { s.disconnect().catch(function () {}); return; }
        etat.etat = "connecte";
        etat.audio_bloque = !s.canPlaybackAudio;
        var suite = Promise.resolve();
        if (micro) suite = suite.then(function () { return regler("micro", true); });
        if (camera) suite = suite.then(function () { return regler("camera", true); });
        return suite;
      });
    }).catch(function () {
      jeton = null;
      if (moi === generation) { salle = null; etat.etat = "attente_serveur"; }
    });
  }

  function regler(quoi, actif) {
    if (!salle || etat.etat !== "connecte") return Promise.resolve("");
    var p = salle.localParticipant;
    var f = quoi === "micro" ? p.setMicrophoneEnabled(actif)
      : quoi === "partage" ? p.setScreenShareEnabled(actif)
      : p.setCameraEnabled(actif);
    return f.then(function () { etat.erreur = ""; return ""; }, function (e) { etat.erreur = code(e); return etat.erreur; });
  }

  function lire() {
    var liste = [];
    if (salle && etat.etat === "connecte") {
      var moi = salle.localParticipant;
      var tous = [moi];
      salle.remoteParticipants.forEach(function (p) { tous.push(p); });
      liste = tous.map(function (p) {
        return { nom: p.name || "", micro: !!p.isMicrophoneEnabled, camera: !!p.isCameraEnabled, moi: p === moi };
      });
      etat.micro = !!moi.isMicrophoneEnabled;
      etat.camera = !!moi.isCameraEnabled;
      etat.partage = !!moi.isScreenShareEnabled;
    }
    return JSON.stringify({
      etat: etat.etat, micro: etat.micro, camera: etat.camera, partage: etat.partage, audio_bloque: etat.audio_bloque,
      erreur: etat.erreur, participants: liste
    });
  }

  window.addEventListener("pagehide", function () { arreterEssai(); fermer(); });

  window.entVisio = {
    essayer: essayer,
    arreterEssai: arreterEssai,
    connecter: connecter,
    micro: function (actif) { return regler("micro", actif); },
    camera: function (actif) { return regler("camera", actif); },
    partage: function (actif) { return regler("partage", actif); },
    ecouter: function () { if (salle) salle.startAudio().catch(function () {}); },
    lire: lire,
    quitter: fermer
  };
})();
