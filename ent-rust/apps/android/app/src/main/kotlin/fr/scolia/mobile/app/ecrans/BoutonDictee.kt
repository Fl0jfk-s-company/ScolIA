package fr.scolia.mobile.app.ecrans

import android.Manifest
import android.content.Context
import android.content.Intent
import android.content.pm.PackageManager
import android.os.Build
import android.os.Bundle
import android.speech.RecognitionListener
import android.speech.RecognizerIntent
import android.speech.SpeechRecognizer
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.result.contract.ActivityResultContracts
import androidx.annotation.RequiresApi
import androidx.compose.foundation.layout.heightIn
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedButton
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberUpdatedState
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.unit.dp
import androidx.core.content.ContextCompat
import fr.scolia.mobile.core.Dictee

/** Bouton « Dicter » ; absent quand l'appareil ne sait pas reconnaître la voix **hors ligne** (aucun repli en ligne). */
@Composable
fun BoutonDictee(surTexte: (String) -> Unit) {
    val contexte = LocalContext.current
    if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.S && SpeechRecognizer.isOnDeviceRecognitionAvailable(contexte)) {
        BoutonDicteeSurAppareil(contexte, surTexte)
    }
}

@RequiresApi(Build.VERSION_CODES.S)
@Composable
private fun BoutonDicteeSurAppareil(contexte: Context, surTexte: (String) -> Unit) {
    var ecoute by remember { mutableStateOf(false) }
    var message by remember { mutableStateOf<String?>(null) }
    val recevoir by rememberUpdatedState(surTexte)
    val moteur = remember {
        SpeechRecognizer.createOnDeviceSpeechRecognizer(contexte).apply {
            setRecognitionListener(object : RecognitionListener {
                override fun onResults(results: Bundle?) {
                    ecoute = false
                    val texte = results?.getStringArrayList(SpeechRecognizer.RESULTS_RECOGNITION)?.firstOrNull()
                    if (texte.isNullOrBlank()) message = Dictee.RIEN else recevoir(texte)
                }

                override fun onError(error: Int) {
                    ecoute = false
                    message = Dictee.RIEN
                }

                override fun onReadyForSpeech(params: Bundle?) = Unit
                override fun onBeginningOfSpeech() = Unit
                override fun onRmsChanged(rmsdB: Float) = Unit
                override fun onBufferReceived(buffer: ByteArray?) = Unit
                override fun onEndOfSpeech() = Unit
                override fun onPartialResults(partialResults: Bundle?) = Unit
                override fun onEvent(eventType: Int, params: Bundle?) = Unit
            })
        }
    }
    DisposableEffect(moteur) { onDispose { moteur.destroy() } }
    fun ecouter() {
        message = null
        ecoute = true
        moteur.startListening(
            Intent(RecognizerIntent.ACTION_RECOGNIZE_SPEECH)
                .putExtra(RecognizerIntent.EXTRA_LANGUAGE_MODEL, RecognizerIntent.LANGUAGE_MODEL_FREE_FORM)
                .putExtra(RecognizerIntent.EXTRA_LANGUAGE, "fr-FR")
                .putExtra(RecognizerIntent.EXTRA_PREFER_OFFLINE, true),
        )
    }
    val demande = rememberLauncherForActivityResult(ActivityResultContracts.RequestPermission()) { accorde ->
        if (accorde) ecouter() else message = Dictee.REFUS
    }
    OutlinedButton(
        onClick = {
            if (ecoute) {
                moteur.stopListening()
                ecoute = false
            } else if (ContextCompat.checkSelfPermission(contexte, Manifest.permission.RECORD_AUDIO) == PackageManager.PERMISSION_GRANTED) {
                ecouter()
            } else {
                demande.launch(Manifest.permission.RECORD_AUDIO)
            }
        },
        modifier = Modifier.heightIn(min = 48.dp).testTag("ia-dicter"),
    ) { Text(if (ecoute) Dictee.ARRETER else Dictee.BOUTON) }
    message?.let { Text(it, color = MaterialTheme.colorScheme.onSurfaceVariant) }
}
