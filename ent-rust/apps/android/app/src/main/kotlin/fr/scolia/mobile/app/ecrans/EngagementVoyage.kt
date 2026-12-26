package fr.scolia.mobile.app.ecrans

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.Button
import androidx.compose.material3.Card
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedButton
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
import fr.scolia.mobile.app.ui.Chargeur
import fr.scolia.mobile.app.ui.DIALOGUE_SECURISE
import fr.scolia.mobile.app.ui.MessageErreur
import fr.scolia.mobile.app.ui.MiseAJour
import fr.scolia.mobile.app.ui.Titre
import fr.scolia.mobile.core.EngagementVoyage
import fr.scolia.mobile.core.EngagementVoyageEcran
import fr.scolia.mobile.core.ErreurApi
import fr.scolia.mobile.core.Lecture
import fr.scolia.mobile.core.engagementsVoyage
import fr.scolia.mobile.core.signerEngagementVoyage
import kotlinx.coroutines.launch

/** Déclaration de l'écran « Autorisation de voyage » (une ligne dans [RegistreEcrans]). */
val ecranEngagementVoyage = EcranDeclare(EngagementVoyageEcran.MODULE) { m, _, _ -> EcranEngagementVoyage(m) }

// « Autorisation de voyage » (famille) : accepter ou refuser, pour son enfant, l'engagement d'une sortie ou d'un voyage. Le serveur juge
// tout (lien parent-enfant, sortie ouverte). Rien en cache hors ligne ; paiements et pièces restent sur le web.

private data class Choix(val e: EngagementVoyage, val decision: String)

@Composable
fun EcranEngagementVoyage(modele: AppModele) {
    val portee = rememberCoroutineScope()
    var choix by remember { mutableStateOf<Choix?>(null) }
    var envoi by remember { mutableStateOf(false) }
    var message by remember { mutableStateOf<String?>(null) }
    var succes by remember { mutableStateOf(false) }

    Column(Modifier.verticalScroll(rememberScrollState()), verticalArrangement = Arrangement.spacedBy(8.dp)) {
        Titre("Autorisation de voyage")
        Chargeur("engagement-voyage", modele::sessionPerdue, {
            val l = try { EngagementVoyageEcran.trier(modele.client!!.engagementsVoyage()) } catch (e: ErreurApi.Interdit) { emptyList() }
            Lecture(l, false, System.currentTimeMillis())
        }) { liste, recharger ->
            fun agir(c: Choix) {
                envoi = true
                portee.launch {
                    message = null
                    try {
                        modele.cles.executer(EngagementVoyageEcran.intention(c.e, c.decision), EngagementVoyageEcran.famille(c.e)) { k ->
                            modele.client!!.signerEngagementVoyage(c.e, c.decision, k)
                        }
                        succes = true
                        message = EngagementVoyageEcran.phrase(c.decision)
                        recharger()
                    } catch (e: ErreurApi.NonAuthentifie) {
                        modele.sessionPerdue()
                    } catch (e: ErreurApi.AppliTropAncienne) {
                        MiseAJour.exiger(e.message)
                    } catch (e: kotlinx.coroutines.CancellationException) {
                        throw e
                    } catch (e: Exception) {
                        succes = false
                        message = e.message ?: "L'opération n'a pas abouti."
                    } finally {
                        envoi = false
                        choix = null
                    }
                }
            }

            if (succes) message?.let { Text(it, Modifier.testTag("engagement-succes")) } else MessageErreur(message)
            if (liste.isEmpty()) Text(EngagementVoyageEcran.AUCUN, Modifier.testTag("engagements-vide"))
            liste.forEach { e ->
                Card(Modifier.fillMaxWidth().testTag("engagement-${e.sortieId}-${e.participantId}")) {
                    Column(Modifier.padding(16.dp), verticalArrangement = Arrangement.spacedBy(4.dp)) {
                        Text(EngagementVoyageEcran.titre(e), style = MaterialTheme.typography.titleMedium)
                        Text(EngagementVoyageEcran.periode(e))
                        e.pointRendezVous?.takeIf { it.isNotBlank() }?.let { Text("Rendez-vous : $it", style = MaterialTheme.typography.bodyMedium) }
                        Text(EngagementVoyageEcran.libelleDecision(e.decision), style = MaterialTheme.typography.bodyMedium)
                        if (e.signable) {
                            Button(enabled = !envoi, onClick = { choix = Choix(e, "accepte") }, modifier = Modifier.fillMaxWidth().heightIn(min = 48.dp).testTag("engagement-accepter-${e.participantId}")) { Text("J'autorise") }
                            OutlinedButton(enabled = !envoi, onClick = { choix = Choix(e, "refuse") }, modifier = Modifier.fillMaxWidth().heightIn(min = 48.dp).testTag("engagement-refuser-${e.participantId}")) { Text("Je refuse") }
                        }
                    }
                }
            }
            Text(EngagementVoyageEcran.MENTION_WEB, style = MaterialTheme.typography.bodySmall, color = MaterialTheme.colorScheme.onSurfaceVariant)

            choix?.let { c ->
                AlertDialog(
                    properties = DIALOGUE_SECURISE,
                    onDismissRequest = { if (!envoi) choix = null },
                    title = { Text(if (c.decision == "accepte") "Autoriser la participation ?" else "Refuser la participation ?") },
                    text = { Text("${EngagementVoyageEcran.titre(c.e)}, ${EngagementVoyageEcran.periode(c.e)}.") },
                    confirmButton = {
                        TextButton(enabled = !envoi, modifier = Modifier.testTag("engagement-confirmer"), onClick = { agir(c) }) { Text(if (c.decision == "accepte") "Autoriser" else "Refuser") }
                    },
                    dismissButton = { TextButton(enabled = !envoi, onClick = { choix = null }) { Text("Retour") } },
                )
            }
        }
    }
}
