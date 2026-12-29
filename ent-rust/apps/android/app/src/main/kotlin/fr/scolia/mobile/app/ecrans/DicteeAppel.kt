package fr.scolia.mobile.app.ecrans

import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.material3.Button
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedButton
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.unit.dp
import fr.scolia.mobile.app.AppModele
import fr.scolia.mobile.core.AbsenceAnnoncee
import fr.scolia.mobile.core.AppelDicte
import fr.scolia.mobile.core.MarqueDicteeIa
import fr.scolia.mobile.core.PropositionAppelIa
import fr.scolia.mobile.core.dicterAppelIa
import fr.scolia.mobile.core.etatIa
import kotlinx.coroutines.launch

// Appel dicté (socle 12, AS13) : la phrase donne une proposition, la personne l'applique puis valide l'appel comme d'habitude.
// Le bloc n'apparaît que si l'assistant est ouvert ; la phrase n'est ni conservée ni envoyée à un modèle.
@Composable
fun DicteeAppel(modele: AppModele, appelId: String, pointer: (MarqueDicteeIa) -> Unit) {
    var actif by remember { mutableStateOf(false) }
    // Sans réponse (hors ligne, assistant fermé), l'appel reste complet à la main.
    LaunchedEffect(appelId) {
        actif = try {
            modele.client!!.etatIa().actif
        } catch (e: kotlinx.coroutines.CancellationException) {
            throw e
        } catch (e: Exception) {
            false
        }
    }
    if (!actif) return
    var ouvert by rememberSaveable(appelId) { mutableStateOf(false) }
    if (!ouvert) {
        TextButton({ ouvert = true }, Modifier.heightIn(min = 48.dp).testTag("dictee-ouvrir")) { Text("Dicter l'appel") }
        return
    }
    var phrase by rememberSaveable(appelId) { mutableStateOf("") }
    var lu by remember(appelId) { mutableStateOf<PropositionAppelIa?>(null) }
    var erreur by remember(appelId) { mutableStateOf<String?>(null) }
    var envoi by remember(appelId) { mutableStateOf(false) }
    val portee = rememberCoroutineScope()
    OutlinedTextField(
        phrase, { phrase = it.take(AbsenceAnnoncee.PHRASE_MAX); lu = null },
        label = { Text("Tous présents sauf…") }, minLines = 2,
        modifier = Modifier.fillMaxWidth().testTag("dictee-phrase"),
    )
    OutlinedButton(
        enabled = phrase.isNotBlank() && !envoi,
        modifier = Modifier.fillMaxWidth().heightIn(min = 48.dp).testTag("dictee-lire"),
        onClick = {
            envoi = true; erreur = null; lu = null
            portee.launch {
                try {
                    lu = modele.client!!.dicterAppelIa(appelId, phrase.trim())
                } catch (e: kotlinx.coroutines.CancellationException) {
                    throw e
                } catch (e: Exception) {
                    erreur = e.message ?: "La phrase n'a pas pu être lue."
                }
                envoi = false
            }
        },
    ) { Text("Lire la phrase") }
    erreur?.let { Text(it, Modifier.testTag("dictee-erreur"), color = MaterialTheme.colorScheme.error) }
    val p = lu ?: return
    p.refus?.let { Text(AbsenceAnnoncee.refus(it), Modifier.testTag("dictee-refus")) }
    p.marques.forEach { Text(AppelDicte.libelle(it)) }
    AppelDicte.reste(p).forEach { Text(it, color = MaterialTheme.colorScheme.error) }
    val applicables = AppelDicte.applicables(p)
    if (applicables.isNotEmpty()) {
        Button(
            onClick = { applicables.forEach(pointer); lu = null; phrase = ""; ouvert = false },
            modifier = Modifier.fillMaxWidth().heightIn(min = 48.dp).testTag("dictee-appliquer"),
        ) { Text(if (applicables.size == 1) "Pointer cet élève" else "Pointer ces ${applicables.size} élèves") }
    }
}
