package fr.scolia.mobile.app.ecrans

import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.material3.Button
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedButton
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.unit.dp
import fr.scolia.mobile.app.AppModele
import fr.scolia.mobile.app.ui.Chargeur
import fr.scolia.mobile.app.ui.Ligne
import fr.scolia.mobile.app.ui.MiseAJour
import fr.scolia.mobile.app.ui.Titre
import fr.scolia.mobile.core.DemandeRemiseBody
import fr.scolia.mobile.core.ErreurApi
import fr.scolia.mobile.core.Lecture
import fr.scolia.mobile.core.PreferencesRepas
import fr.scolia.mobile.core.RemiseRepas
import fr.scolia.mobile.core.Restauration
import fr.scolia.mobile.core.RestaurationPlus
import fr.scolia.mobile.core.demanderRemiseRepas
import fr.scolia.mobile.core.poserPreferencesRepas
import fr.scolia.mobile.core.preferencesRepas
import fr.scolia.mobile.core.remisesRepas
import kotlinx.coroutines.launch
import java.time.LocalDate

private data class ChoixEtRemises(val preferences: PreferencesRepas?, val remises: List<RemiseRepas>?)

/**
 * Choix alimentaires (R7) et remises (R6) d'un élève. Rien n'est montré à un élève mineur : le serveur refuse, et la
 * famille déclare. La remise porte sur la semaine affichée.
 */
@Composable
fun PreferencesEtRemises(modele: AppModele, eleveId: String, lundi: LocalDate) {
    val client = modele.client!!
    var ouvert by remember(eleveId) { mutableStateOf(false) }
    var version by remember(eleveId) { mutableIntStateOf(0) }
    var message by remember(eleveId) { mutableStateOf<String?>(null) }
    var envoi by remember(eleveId) { mutableStateOf(false) }
    val portee = rememberCoroutineScope()
    val large = Modifier.fillMaxWidth().heightIn(min = 48.dp)

    fun envoyer(action: suspend () -> Unit, succes: String) {
        envoi = true
        portee.launch {
            try {
                action()
                message = succes
            } catch (e: ErreurApi.NonAuthentifie) {
                modele.sessionPerdue()
            } catch (e: ErreurApi.AppliTropAncienne) {
                MiseAJour.exiger(e.message)
            } catch (e: kotlinx.coroutines.CancellationException) {
                throw e
            } catch (e: Exception) {
                message = e.message ?: "L'opération n'a pas abouti. Réessayez."
            }
            envoi = false
            version++
        }
    }

    OutlinedButton(onClick = { ouvert = !ouvert }, modifier = large.testTag("choix-remises-$eleveId")) { Text("Choix alimentaires et remises") }
    if (!ouvert) return
    message?.let { Text(it) }
    Chargeur("choix-$eleveId-$version", modele::sessionPerdue, {
        val preferences = try { client.preferencesRepas(eleveId) } catch (e: ErreurApi.Interdit) { null }
        val remises = try { client.remisesRepas(eleveId) } catch (e: ErreurApi.Interdit) { null }
        Lecture(ChoixEtRemises(preferences, remises), false, System.currentTimeMillis())
    }) { d, _ ->
        val p = d.preferences
        if (p != null && (p.actives || p.codes.isNotEmpty())) {
            Titre("Choix alimentaires")
            Text("Vus de la seule restauration. Une allergie se signale à l'infirmerie, pas ici.", style = MaterialTheme.typography.bodySmall)
            RestaurationPlus.PREFERENCES.forEach { code ->
                val actif = code in p.codes
                val modif = large.testTag("preference-$code")
                val bascule: () -> Unit = {
                    envoyer({ client.poserPreferencesRepas(eleveId, RestaurationPlus.basculer(p.codes, code)) }, "Choix enregistrés.")
                }
                if (actif) Button(onClick = bascule, enabled = !envoi, modifier = modif) { Text("✓ ${RestaurationPlus.libelle(code)}") }
                else OutlinedButton(onClick = bascule, enabled = !envoi, modifier = modif) { Text(RestaurationPlus.libelle(code)) }
            }
        }
        val remises = d.remises
        if (remises != null) {
            Titre("Remise pour la semaine du ${Restauration.libelleJour(lundi)}")
            remises.forEach { r -> Ligne("Du ${r.du} au ${r.au}", RestaurationPlus.libelle(r.motif), RestaurationPlus.libelle(r.statut)) }
            RestaurationPlus.MOTIFS_REMISE.forEach { motif ->
                OutlinedButton(
                    enabled = !envoi,
                    modifier = large.testTag("remise-$motif"),
                    onClick = {
                        val corps = DemandeRemiseBody(lundi.toString(), lundi.plusDays(4).toString(), motif)
                        envoyer({ client.demanderRemiseRepas(eleveId, corps) }, "Demande envoyée.")
                    },
                ) { Text("Demander : ${RestaurationPlus.libelle(motif)}") }
            }
        }
    }
}
