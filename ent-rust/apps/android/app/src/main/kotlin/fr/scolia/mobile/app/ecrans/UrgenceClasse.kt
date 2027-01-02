package fr.scolia.mobile.app.ecrans

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.Button
import androidx.compose.material3.ButtonDefaults
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.unit.dp
import fr.scolia.mobile.app.AppModele
import fr.scolia.mobile.app.ui.MiseAJour
import fr.scolia.mobile.core.ErreurApi
import fr.scolia.mobile.core.UrgenceClasse
import fr.scolia.mobile.core.urgenceClasse
import kotlin.coroutines.cancellation.CancellationException
import kotlinx.coroutines.launch

/** « Urgence en classe » sur la feuille d'appel : deux gestes (le bouton, puis « Prévenir maintenant »). */
@Composable
fun BoutonUrgenceClasse(modele: AppModele) {
    var ouvert by remember { mutableStateOf(false) }
    var lieu by remember { mutableStateOf("") }
    var envoi by remember { mutableStateOf(false) }
    var resultat by remember { mutableStateOf<String?>(null) }
    val portee = rememberCoroutineScope()

    Button(
        onClick = { resultat = null; ouvert = true },
        colors = ButtonDefaults.buttonColors(containerColor = MaterialTheme.colorScheme.error),
        modifier = Modifier.heightIn(min = 48.dp).testTag("urgence-classe"),
    ) { Text("Urgence en classe") }
    if (!ouvert) return
    AlertDialog(
        onDismissRequest = { if (!envoi) ouvert = false },
        title = { Text("Urgence en classe") },
        text = {
            Column(verticalArrangement = Arrangement.spacedBy(8.dp)) {
                Text("L'infirmerie et la vie scolaire sont prévenues immédiatement. " + UrgenceClasse.SECOURS)
                OutlinedTextField(lieu, { lieu = it }, label = { Text("Salle ou lieu") }, modifier = Modifier.fillMaxWidth())
                resultat?.let { Text(it, color = MaterialTheme.colorScheme.error) }
            }
        },
        confirmButton = {
            TextButton(
                enabled = !envoi && lieu.isNotBlank(),
                onClick = {
                    envoi = true
                    portee.launch {
                        try {
                            resultat = UrgenceClasse.compteRendu(modele.client!!.urgenceClasse(lieu.trim(), null))
                        } catch (x: CancellationException) {
                            throw x
                        } catch (x: ErreurApi.NonAuthentifie) {
                            modele.sessionPerdue()
                        } catch (x: ErreurApi.AppliTropAncienne) {
                            MiseAJour.exiger(x.message)
                        } catch (x: Exception) {
                            resultat = "${x.message ?: "L'alerte n'est pas partie."} Appelez le 112 et l'accueil."
                        } finally {
                            envoi = false
                        }
                    }
                },
            ) { Text("Prévenir maintenant") }
        },
        dismissButton = { TextButton(enabled = !envoi, onClick = { ouvert = false }) { Text("Fermer") } },
    )
}
