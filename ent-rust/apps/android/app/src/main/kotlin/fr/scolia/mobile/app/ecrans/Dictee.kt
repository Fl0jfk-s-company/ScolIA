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
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedButton
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.unit.dp
import androidx.core.content.ContextCompat
import fr.scolia.mobile.core.Dictee
import java.util.Locale

/**
 * Dictée **sur l'appareil** (socle 30, CH9) : reconnaissance vocale locale seulement (API 33 et plus, `createOnDeviceSpeechRecognizer`),
 * jamais de service en ligne ; si l'appareil ne l'offre pas, le bouton n'apparaît pas. Aucun son n'est conservé ni envoyé.
 */
internal fun dicteeDisponible(contexte: Context): Boolean =
    Build.VERSION.SDK_INT >= Build.VERSION_CODES.TIRAMISU && SpeechRecognizer.isOnDeviceRecognitionAvailable(contexte)

/**
 * Bouton « Dicter » : à la fin de l'écoute, [auTexte] reçoit le texte reconnu (à ajouter au champ avec `Dictee.ajouter`).
 * Le micro est demandé au premier usage.
 */
@Composable
fun BoutonDictee(auTexte: (String) -> Unit, modifier: Modifier = Modifier) {
    val contexte = LocalContext.current
    if (!dicteeDisponible(contexte)) return
    var ecoute by remember { mutableStateOf(false) }
    var message by remember { mutableStateOf<String?>(null) }
    val reconnaisseur = remember { arrayOfNulls<SpeechRecognizer>(1) }

    fun arreter() {
        reconnaisseur[0]?.destroy()
        reconnaisseur[0] = null
        ecoute = false
    }

    fun demarrer() {
        if (Build.VERSION.SDK_INT < Build.VERSION_CODES.TIRAMISU) return
        message = null
        val r = SpeechRecognizer.createOnDeviceSpeechRecognizer(contexte)
        reconnaisseur[0] = r
        r.setRecognitionListener(object : RecognitionListener {
            override fun onResults(results: Bundle?) {
                val t = results?.getStringArrayList(SpeechRecognizer.RESULTS_RECOGNITION)?.firstOrNull().orEmpty()
                arreter()
                auTexte(t)
            }
            override fun onError(error: Int) {
                arreter()
                message = Dictee.INDISPONIBLE
            }
            override fun onReadyForSpeech(params: Bundle?) {}
            override fun onBeginningOfSpeech() {}
            override fun onRmsChanged(rmsdB: Float) {}
            override fun onBufferReceived(buffer: ByteArray?) {}
            override fun onEndOfSpeech() {}
            override fun onPartialResults(partialResults: Bundle?) {}
            override fun onEvent(eventType: Int, params: Bundle?) {}
        })
        val intent = Intent(RecognizerIntent.ACTION_RECOGNIZE_SPEECH).apply {
            putExtra(RecognizerIntent.EXTRA_LANGUAGE_MODEL, RecognizerIntent.LANGUAGE_MODEL_FREE_FORM)
            putExtra(RecognizerIntent.EXTRA_LANGUAGE, Locale.FRANCE.toLanguageTag())
            putExtra(RecognizerIntent.EXTRA_PREFER_OFFLINE, true)
        }
        ecoute = true
        r.startListening(intent)
    }

    val demandeMicro = rememberLauncherForActivityResult(ActivityResultContracts.RequestPermission()) { accorde ->
        if (accorde) demarrer() else message = Dictee.PERMISSION_REFUSEE
    }
    DisposableEffect(Unit) { onDispose { arreter() } }

    Column(modifier) {
        OutlinedButton(
            onClick = {
                if (ecoute) {
                    arreter()
                } else if (ContextCompat.checkSelfPermission(contexte, Manifest.permission.RECORD_AUDIO) == PackageManager.PERMISSION_GRANTED) {
                    demarrer()
                } else {
                    demandeMicro.launch(Manifest.permission.RECORD_AUDIO)
                }
            },
            modifier = Modifier.fillMaxWidth().heightIn(min = 48.dp).testTag("assistant-dicter"),
        ) { Text(if (ecoute) "Arrêter la dictée" else "Dicter") }
        Text(if (ecoute) Dictee.EN_COURS else Dictee.MENTION, style = MaterialTheme.typography.bodySmall, color = MaterialTheme.colorScheme.onSurfaceVariant)
        message?.let { Text(it, color = MaterialTheme.colorScheme.error) }
    }
}
