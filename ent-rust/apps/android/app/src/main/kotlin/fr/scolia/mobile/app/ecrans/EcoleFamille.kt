package fr.scolia.mobile.app.ecrans

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.material3.Button
import androidx.compose.material3.OutlinedButton
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.Text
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
import fr.scolia.mobile.app.ui.Chargeur
import fr.scolia.mobile.app.ui.Ligne
import fr.scolia.mobile.app.ui.MiseAJour
import fr.scolia.mobile.app.ui.Titre
import fr.scolia.mobile.core.AppelParent
import fr.scolia.mobile.core.EcoleFamille
import fr.scolia.mobile.core.ErreurApi
import fr.scolia.mobile.core.Lecture
import fr.scolia.mobile.core.appelsFamilleEcole
import fr.scolia.mobile.core.declarerAbsenceFamille
import fr.scolia.mobile.core.motifsAccueil
import kotlinx.coroutines.launch
import java.time.LocalDate
import java.time.ZoneId

/** Appel du premier degré vu par la famille (trente jours) et annonce d'une absence. Absent sans appel d'école. */
@Composable
fun SectionAppelEcoleFamille(modele: AppModele, eleveId: String) {
    val client = modele.client!!
    val aujourdhui = LocalDate.now(ZoneId.of("Europe/Paris"))
    Chargeur("ecole-appel-famille:$eleveId", modele::sessionPerdue, {
        Lecture(client.appelsFamilleEcole(eleveId, aujourdhui.minusDays(30).toString(), aujourdhui.toString()), false, System.currentTimeMillis())
    }) { appels, _ ->
        if (appels.isNotEmpty()) {
            Titre("Appel à l'école")
            AnnonceAbsence(modele, eleveId, aujourdhui.toString())
            appels.forEach { Ligne(EcoleFamille.libelle(it), EcoleFamille.presence(it), modifier = Modifier.testTag("ecole-appel-ligne")) }
        }
    }
}

@Composable
private fun AnnonceAbsence(modele: AppModele, eleveId: String, defaut: String) {
    val client = modele.client!!
    val portee = rememberCoroutineScope()
    var ouvert by remember(eleveId) { mutableStateOf(false) }
    var jour by remember(eleveId) { mutableStateOf(defaut) }
    var moment by remember(eleveId) { mutableStateOf("journee") }
    var motif by remember(eleveId) { mutableStateOf("") }
    var envoi by remember(eleveId) { mutableStateOf(false) }
    var message by remember(eleveId) { mutableStateOf<String?>(null) }
    message?.let { Text(it) }
    if (!ouvert) {
        OutlinedButton({ ouvert = true; message = null }, Modifier.fillMaxWidth().testTag("ecole-absence-annoncer")) { Text("Prévenir d'une absence") }
        return
    }
    Column(verticalArrangement = Arrangement.spacedBy(8.dp)) {
        OutlinedTextField(jour, { jour = it }, label = { Text("Jour (AAAA-MM-JJ)") }, modifier = Modifier.fillMaxWidth())
        EcoleFamille.MOMENTS.forEach { (code, libelle) ->
            if (moment == code) Button({}, Modifier.fillMaxWidth()) { Text(libelle) }
            else OutlinedButton({ moment = code }, Modifier.fillMaxWidth()) { Text(libelle) }
        }
        Chargeur("ecole-absence-motifs", modele::sessionPerdue, {
            Lecture(AppelParent.motifsProposes(client.motifsAccueil()), false, System.currentTimeMillis())
        }) { motifs, _ ->
            motifs.forEach { m ->
                if (motif == m.code) Button({}, Modifier.fillMaxWidth()) { Text(m.libelle) }
                else OutlinedButton({ motif = m.code }, Modifier.fillMaxWidth()) { Text(m.libelle) }
            }
        }
        val corps = EcoleFamille.corps(eleveId, jour, moment, motif)
        Button(
            onClick = {
                val c = corps ?: return@Button
                envoi = true
                portee.launch {
                    try {
                        modele.cles.executer(EcoleFamille.intention(c)) { k -> client.declarerAbsenceFamille(c, k) }
                        message = "Absence annoncée : l'école en est prévenue."
                        ouvert = false
                    } catch (e: ErreurApi.NonAuthentifie) {
                        modele.sessionPerdue()
                    } catch (e: ErreurApi.AppliTropAncienne) {
                        MiseAJour.exiger(e.message)
                    } catch (e: kotlinx.coroutines.CancellationException) {
                        throw e
                    } catch (e: Exception) {
                        message = e.message ?: "Envoi impossible."
                    } finally {
                        envoi = false
                    }
                }
            },
            enabled = !envoi && corps != null,
            modifier = Modifier.fillMaxWidth().testTag("ecole-absence-envoyer"),
        ) { Text("Envoyer") }
    }
}
