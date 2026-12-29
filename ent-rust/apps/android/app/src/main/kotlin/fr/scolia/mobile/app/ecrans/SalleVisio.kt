package fr.scolia.mobile.app.ecrans

import android.Manifest
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.result.contract.ActivityResultContracts
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.material3.Button
import androidx.compose.material3.OutlinedButton
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.unit.dp
import androidx.compose.ui.viewinterop.AndroidView
import fr.scolia.mobile.app.ui.MessageErreur
import io.livekit.android.LiveKit
import io.livekit.android.events.RoomEvent
import io.livekit.android.events.collect
import io.livekit.android.renderer.TextureViewRenderer
import io.livekit.android.room.track.VideoTrack
import kotlinx.coroutines.launch

/**
 * Salle de visioconférence (socle 33 : rendez-vous, cours, réunion, appel) avec le SDK LiveKit natif. L'adresse et le jeton viennent d'être
 * rendus par le serveur : ils ne vont que dans `connect`, jamais dans l'état sauvegardé, un journal ou un message.
 * Micro et caméra sont demandés à l'entrée ; refusés, on rejoint en simple écoute. [quitter] ferme la salle.
 */
@Composable
fun SalleVisio(url: String, jeton: String, quitter: () -> Unit) {
    val contexte = LocalContext.current
    val portee = rememberCoroutineScope()
    val salle = remember { LiveKit.create(contexte.applicationContext) }
    var piste by remember { mutableStateOf<VideoTrack?>(null) }
    var rendu by remember { mutableStateOf<TextureViewRenderer?>(null) }
    var erreur by remember { mutableStateOf<String?>(null) }
    var connecte by remember { mutableStateOf(false) }
    var micro by remember { mutableStateOf(true) }
    var camera by remember { mutableStateOf(true) }
    var droitsDemandes by remember { mutableStateOf(false) }
    var droitMicro by remember { mutableStateOf(false) }
    var droitCamera by remember { mutableStateOf(false) }

    val demande = rememberLauncherForActivityResult(ActivityResultContracts.RequestMultiplePermissions()) { r ->
        droitMicro = r[Manifest.permission.RECORD_AUDIO] == true
        droitCamera = r[Manifest.permission.CAMERA] == true
        droitsDemandes = true
    }
    LaunchedEffect(Unit) { demande.launch(arrayOf(Manifest.permission.RECORD_AUDIO, Manifest.permission.CAMERA)) }

    LaunchedEffect(droitsDemandes) {
        if (!droitsDemandes) return@LaunchedEffect
        try {
            salle.connect(url, jeton)
            connecte = true
        } catch (e: kotlinx.coroutines.CancellationException) {
            throw e
        } catch (e: Exception) {
            erreur = "Impossible de rejoindre la salle. Réessayez dans un instant."
            return@LaunchedEffect
        }
        // Micro et caméra se règlent chacun à part : un refus de l'un n'empêche ni la connexion ni l'autre.
        micro = activer(droitMicro, "Le micro n'a pas pu être activé.", { salle.localParticipant.setMicrophoneEnabled(true) }) { erreur = it }
        camera = activer(droitCamera, "La caméra n'a pas pu être activée.", { salle.localParticipant.setCameraEnabled(true) }) { erreur = it }
    }
    LaunchedEffect(Unit) {
        salle.events.collect { e ->
            when (e) {
                is RoomEvent.TrackSubscribed -> (e.track as? VideoTrack)?.let { piste = it }
                is RoomEvent.Disconnected -> { connecte = false; erreur = "Vous avez été déconnecté de la salle." }
                else -> Unit
            }
        }
    }
    DisposableEffect(piste, rendu) {
        val p = piste
        val r = rendu
        if (p != null && r != null) p.addRenderer(r)
        onDispose { if (p != null && r != null) p.removeRenderer(r) }
    }
    DisposableEffect(Unit) {
        onDispose {
            salle.disconnect()
            salle.release()
        }
    }

    Column(Modifier.fillMaxWidth(), verticalArrangement = Arrangement.spacedBy(8.dp)) {
        Text(if (connecte) "Visioconférence en cours" else "Connexion à la salle…", modifier = Modifier.testTag("visio-etat"))
        AndroidView(
            factory = { c -> TextureViewRenderer(c).also { salle.initVideoRenderer(it); it.keepScreenOn = true; rendu = it } },
            modifier = Modifier.fillMaxWidth().height(260.dp).testTag("visio-video"),
        )
        if (piste == null && connecte) Text("En attente de votre interlocuteur…")
        MessageErreur(erreur)
        Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
            OutlinedButton(
                enabled = connecte && droitMicro,
                modifier = Modifier.heightIn(min = 48.dp).testTag("visio-micro"),
                onClick = {
                    portee.launch {
                        val voulu = !micro
                        if (try { salle.localParticipant.setMicrophoneEnabled(voulu); true } catch (e: kotlinx.coroutines.CancellationException) { throw e } catch (e: Exception) { false }) micro = voulu else erreur = "Le micro n'a pas pu être modifié."
                    }
                },
            ) { Text(if (micro) "Couper le micro" else "Activer le micro") }
            OutlinedButton(
                enabled = connecte && droitCamera,
                modifier = Modifier.heightIn(min = 48.dp).testTag("visio-camera"),
                onClick = {
                    portee.launch {
                        val voulu = !camera
                        if (try { salle.localParticipant.setCameraEnabled(voulu); true } catch (e: kotlinx.coroutines.CancellationException) { throw e } catch (e: Exception) { false }) camera = voulu else erreur = "La caméra n'a pas pu être modifiée."
                    }
                },
            ) { Text(if (camera) "Couper la caméra" else "Activer la caméra") }
        }
        Button(onClick = quitter, modifier = Modifier.heightIn(min = 48.dp).testTag("visio-quitter")) { Text("Quitter la salle") }
    }
}

/** Active une piste si le droit est accordé ; retourne l'état obtenu (faux si refusé ou en échec, avec le message d'échec). */
private suspend fun activer(droit: Boolean, echec: String, action: suspend () -> Unit, signaler: (String) -> Unit): Boolean {
    if (!droit) return false
    return try {
        action()
        true
    } catch (e: kotlinx.coroutines.CancellationException) {
        throw e
    } catch (e: Exception) {
        signaler(echec)
        false
    }
}
