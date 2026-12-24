package fr.scolia.mobile.app.ecrans

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.Card
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedButton
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.semantics.LiveRegionMode
import androidx.compose.ui.semantics.liveRegion
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.unit.dp
import fr.scolia.mobile.app.AppModele
import fr.scolia.mobile.app.ui.Chargeur
import fr.scolia.mobile.app.ui.DIALOGUE_SECURISE
import fr.scolia.mobile.app.ui.Ligne
import fr.scolia.mobile.app.ui.MessageErreur
import fr.scolia.mobile.app.ui.MiseAJour
import fr.scolia.mobile.app.ui.Titre
import fr.scolia.mobile.core.ErreurApi
import fr.scolia.mobile.core.ExclusionCours
import fr.scolia.mobile.core.ExclusionsCours
import fr.scolia.mobile.core.Lecture
import fr.scolia.mobile.core.confirmerArriveeExclusion
import fr.scolia.mobile.core.exclusionsDuJour
import kotlinx.coroutines.launch
import java.time.LocalDate

/** Déclaration de l'écran du module « Exclus de cours » (une ligne dans [RegistreEcrans]). */
val ecranExclusionsCours = EcranDeclare(ExclusionsCours.MODULE) { m, _, _ -> EcranExclusionsCours(m) }

private fun <T> directe(v: T): Lecture<T> = Lecture(v, false, System.currentTimeMillis())

/**
 * Discipline (socle 13, D11) : les élèves exclus de cours aujourd'hui ; la vie scolaire confirme leur arrivée. Les élèves
 * « pas encore arrivés » sont en premier. Le motif n'est jamais affiché. Lecture directe, aucune copie hors ligne.
 */
@Composable
fun EcranExclusionsCours(modele: AppModele) {
    val client = modele.client!!
    var version by remember { mutableIntStateOf(0) }
    var choisi by remember { mutableStateOf<ExclusionCours?>(null) }
    var envoi by remember { mutableStateOf(false) }
    var erreur by remember { mutableStateOf<String?>(null) }
    var info by remember { mutableStateOf<String?>(null) }
    val portee = rememberCoroutineScope()

    Column(Modifier.verticalScroll(rememberScrollState()), verticalArrangement = Arrangement.spacedBy(8.dp)) {
        Titre("Exclus de cours")
        info?.let { Card(Modifier.fillMaxWidth().semantics { liveRegion = LiveRegionMode.Polite }.testTag("exclusions-info")) { Text(it, Modifier.padding(16.dp)) } }
        MessageErreur(erreur)
        Chargeur("exclusions-jour#$version", modele::sessionPerdue, { directe(ExclusionsCours.ordonner(client.exclusionsDuJour(LocalDate.now().toString()))) }) { l, recharger ->
            Text(ExclusionsCours.resume(l), style = MaterialTheme.typography.bodyMedium)
            l.forEach { e ->
                Row(Modifier.fillMaxWidth(), verticalAlignment = Alignment.CenterVertically) {
                    Column(Modifier.weight(1f)) {
                        Ligne(e.eleveNom + (e.classe?.let { " ($it)" } ?: ""), ExclusionsCours.statut(e) + "\n" + ExclusionsCours.detail(e))
                    }
                    if (e.arriveeLe == null) {
                        OutlinedButton(
                            onClick = { erreur = null; info = null; choisi = e },
                            modifier = Modifier.heightIn(min = 48.dp).testTag("exclusion-arrivee-${e.punitionId}"),
                        ) { Text("Arrivé") }
                    }
                }
                HorizontalDivider()
            }
            TextButton(onClick = recharger, modifier = Modifier.heightIn(min = 48.dp)) { Text("Actualiser") }
        }
    }

    choisi?.let { e ->
        AlertDialog(
            properties = DIALOGUE_SECURISE,
            onDismissRequest = { if (!envoi) choisi = null },
            title = { Text(ExclusionsCours.question(e.eleveNom)) },
            confirmButton = {
                TextButton(
                    enabled = !envoi,
                    modifier = Modifier.testTag("exclusion-confirmer"),
                    onClick = {
                        envoi = true
                        portee.launch {
                            erreur = null
                            try {
                                modele.cles.executer(ExclusionsCours.intention(e.punitionId)) { k -> client.confirmerArriveeExclusion(e.punitionId, k) }
                                info = "Arrivée de ${e.eleveNom} enregistrée."
                                version++
                            } catch (x: ErreurApi.NonAuthentifie) {
                                modele.sessionPerdue()
                            } catch (x: ErreurApi.AppliTropAncienne) {
                                MiseAJour.exiger(x.message)
                            } catch (x: kotlinx.coroutines.CancellationException) {
                                throw x
                            } catch (x: ErreurApi.HorsLigne) {
                                erreur = ExclusionsCours.MESSAGE_COUPURE
                                version++
                            } catch (x: Exception) {
                                erreur = x.message
                                version++
                            } finally {
                                envoi = false
                                choisi = null
                            }
                        }
                    },
                ) { Text("Confirmer") }
            },
            dismissButton = { TextButton(enabled = !envoi, onClick = { choisi = null }) { Text("Annuler") } },
        )
    }
}
