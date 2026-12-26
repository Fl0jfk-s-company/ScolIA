package fr.scolia.mobile.app.ecrans

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.Button
import androidx.compose.material3.HorizontalDivider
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
import fr.scolia.mobile.app.ui.MessageErreur
import fr.scolia.mobile.app.ui.MiseAJour
import fr.scolia.mobile.app.ui.Titre
import fr.scolia.mobile.core.ErreurApi
import fr.scolia.mobile.core.Lecture
import fr.scolia.mobile.core.PlanningService
import fr.scolia.mobile.core.echangesService
import fr.scolia.mobile.core.monPlanningService
import fr.scolia.mobile.core.repondreEchangeService
import java.time.DayOfWeek
import java.time.LocalDate
import java.time.temporal.TemporalAdjusters
import kotlinx.coroutines.launch

/** Déclaration de l'écran « Mon planning de service » (une ligne dans [RegistreEcrans]). */
val ecranPlanningService = EcranDeclare(PlanningService.MODULE) { m, _, _ -> EcranPlanningService(m) }

/** Ses services de la semaine et de la suivante, et les échanges à accepter ou refuser. */
@Composable
fun EcranPlanningService(modele: AppModele) {
    val client = modele.client!!
    var version by remember { mutableIntStateOf(0) }
    var envoi by remember { mutableStateOf(false) }
    var erreur by remember { mutableStateOf<String?>(null) }
    val portee = rememberCoroutineScope()
    val lundi = remember { LocalDate.now().with(TemporalAdjusters.previousOrSame(DayOfWeek.MONDAY)) }

    fun repondre(id: String, accepter: Boolean) {
        envoi = true
        erreur = null
        portee.launch {
            try {
                client.repondreEchangeService(id, accepter)
            } catch (e: ErreurApi.NonAuthentifie) {
                modele.sessionPerdue()
            } catch (e: ErreurApi.AppliTropAncienne) {
                MiseAJour.exiger(e.message)
            } catch (e: kotlinx.coroutines.CancellationException) {
                throw e
            } catch (e: Exception) {
                erreur = e.message
            } finally {
                envoi = false
                version++
            }
        }
    }

    Column(Modifier.verticalScroll(rememberScrollState()), verticalArrangement = Arrangement.spacedBy(8.dp)) {
        Titre("Mon planning de service")
        MessageErreur(erreur)
        Chargeur(version, modele::sessionPerdue, {
            Lecture(client.monPlanningService(lundi.toString(), lundi.plusDays(13).toString()), false, System.currentTimeMillis())
        }) { l, _ ->
            if (l.isEmpty()) Text("Aucun service prévu ces deux semaines.", modifier = Modifier.testTag("planning-vide"))
            l.forEach { s ->
                Ligne(PlanningService.titre(s), PlanningService.horaire(s), if (s.absent) "Absent" else "")
            }
        }
        HorizontalDivider()
        Text("Échanges", style = MaterialTheme.typography.titleMedium)
        // Un compte sans fiche d'agent n'a pas d'échanges : le refus du serveur n'est pas une panne à montrer.
        Chargeur(version, modele::sessionPerdue, {
            val l = try {
                client.echangesService()
            } catch (e: ErreurApi.Interdit) {
                emptyList()
            }
            Lecture(l, false, System.currentTimeMillis())
        }) { l, _ ->
            val miens = PlanningService.miens(l)
            if (miens.isEmpty()) Text("Aucun échange.")
            miens.forEach { e ->
                Text(PlanningService.texte(e))
                Text(PlanningService.etat(e), style = MaterialTheme.typography.bodySmall)
                if (PlanningService.aRepondre(e)) {
                    Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                        Button(
                            onClick = { repondre(e.id, true) },
                            enabled = !envoi,
                            modifier = Modifier.heightIn(min = 48.dp).testTag("echange-oui-${e.id}"),
                        ) { Text("Accepter") }
                        OutlinedButton(
                            onClick = { repondre(e.id, false) },
                            enabled = !envoi,
                            modifier = Modifier.heightIn(min = 48.dp).testTag("echange-non-${e.id}"),
                        ) { Text("Refuser") }
                    }
                }
            }
        }
    }
}
