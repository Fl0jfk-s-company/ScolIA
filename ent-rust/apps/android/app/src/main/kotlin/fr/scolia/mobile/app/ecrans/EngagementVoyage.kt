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
import fr.scolia.mobile.core.Profil
import fr.scolia.mobile.core.opposerEngagementVoyage
import fr.scolia.mobile.core.engagementsVoyage
import fr.scolia.mobile.core.signerEngagementVoyage
import kotlinx.coroutines.launch

/** Déclaration de l'écran « Autorisation de voyage » (une ligne dans [RegistreEcrans]). */
val ecranEngagementVoyage = EcranDeclare(EngagementVoyageEcran.MODULE) { m, c, _ -> EcranEngagementVoyage(m, c.espace.profil) }

// « Autorisation de voyage » (famille, élève majeur) : accepter ou refuser l'engagement d'une sortie ou d'un voyage, pour son enfant ou pour
// soi-même quand on est majeur ; un titulaire peut aussi s'opposer. Le serveur juge tout (lien, majorité, sortie ouverte, prix à jour).
// Rien en cache hors ligne ; paiements et pièces restent sur le web.

private data class Choix(val e: EngagementVoyage, val decision: String)

@Composable
fun EcranEngagementVoyage(modele: AppModele, profil: Profil = Profil.FAMILLE) {
    val portee = rememberCoroutineScope()
    var choix by remember { mutableStateOf<Choix?>(null) }
    var opposition by remember { mutableStateOf<EngagementVoyage?>(null) }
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
                    } catch (e: ErreurApi.Refus) {
                        // Le prix ou la sortie ont pu changer depuis : la carte se relit avant un nouvel essai.
                        succes = false
                        message = e.message ?: "L'opération n'a pas abouti."
                        recharger()
                    } catch (e: Exception) {
                        succes = false
                        message = e.message ?: "L'opération n'a pas abouti."
                    } finally {
                        envoi = false
                        choix = null
                    }
                }
            }

            fun opposer(e: EngagementVoyage) {
                envoi = true
                portee.launch {
                    message = null
                    try {
                        modele.cles.executer(EngagementVoyageEcran.intentionOpposition(e), EngagementVoyageEcran.famille(e)) { k ->
                            modele.client!!.opposerEngagementVoyage(e, k)
                        }
                        succes = true
                        message = EngagementVoyageEcran.OPPOSITION
                        recharger()
                    } catch (x: ErreurApi.NonAuthentifie) {
                        modele.sessionPerdue()
                    } catch (x: ErreurApi.AppliTropAncienne) {
                        MiseAJour.exiger(x.message)
                    } catch (x: kotlinx.coroutines.CancellationException) {
                        throw x
                    } catch (x: ErreurApi.Refus) {
                        // Le prix ou la sortie ont pu changer depuis : la carte se relit avant un nouvel essai.
                        succes = false
                        message = x.message ?: "L'opération n'a pas abouti."
                        recharger()
                    } catch (x: Exception) {
                        succes = false
                        message = x.message ?: "L'opération n'a pas abouti."
                    } finally {
                        envoi = false
                        opposition = null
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
                        e.destinationLibelle?.takeIf { it.isNotBlank() }?.let { Text(it, style = MaterialTheme.typography.bodyMedium) }
                        e.pointRendezVous?.takeIf { it.isNotBlank() }?.let { Text("Rendez-vous : $it", style = MaterialTheme.typography.bodyMedium) }
                        EngagementVoyageEcran.libellePrix(e)?.let { Text(it, style = MaterialTheme.typography.titleSmall, modifier = Modifier.testTag("engagement-prix-${e.participantId}")) }
                        EngagementVoyageEcran.libellePaiement(e)?.let { Text(it, style = MaterialTheme.typography.bodyMedium) }
                        Text(EngagementVoyageEcran.libelleDecision(e.decision), style = MaterialTheme.typography.bodyMedium)
                        if (e.signable) {
                            if (e.inscriptionsCloses) {
                                Text("Inscriptions closes : pour autoriser, adressez-vous au secrétariat.", style = MaterialTheme.typography.bodyMedium, modifier = Modifier.testTag("engagement-closes-${e.participantId}"))
                            } else {
                                Button(enabled = !envoi, onClick = { choix = Choix(e, "accepte") }, modifier = Modifier.fillMaxWidth().heightIn(min = 48.dp).testTag("engagement-accepter-${e.participantId}")) { Text("J'autorise") }
                            }
                            OutlinedButton(enabled = !envoi, onClick = { choix = Choix(e, "refuse") }, modifier = Modifier.fillMaxWidth().heightIn(min = 48.dp).testTag("engagement-refuser-${e.participantId}")) { Text("Je refuse") }
                        }
                        if (EngagementVoyageEcran.peutOpposer(profil, e)) {
                            TextButton(enabled = !envoi, onClick = { opposition = e }, modifier = Modifier.fillMaxWidth().heightIn(min = 48.dp).testTag("engagement-opposer-${e.participantId}")) { Text("Je m'oppose à cette sortie") }
                        }
                    }
                }
            }
            Text(EngagementVoyageEcran.MENTION_WEB, style = MaterialTheme.typography.bodySmall, color = MaterialTheme.colorScheme.onSurfaceVariant)

            opposition?.let { e ->
                AlertDialog(
                    properties = DIALOGUE_SECURISE,
                    onDismissRequest = { if (!envoi) opposition = null },
                    title = { Text("Confirmer votre opposition ?") },
                    text = { Text("${EngagementVoyageEcran.titre(e)}. ${EngagementVoyageEcran.MENTION_OPPOSITION}") },
                    confirmButton = {
                        TextButton(enabled = !envoi, modifier = Modifier.testTag("engagement-opposition-confirmer"), onClick = { opposer(e) }) { Text("Confirmer mon opposition") }
                    },
                    dismissButton = { TextButton(enabled = !envoi, onClick = { opposition = null }) { Text("Retour") } },
                )
            }

            choix?.let { c ->
                AlertDialog(
                    properties = DIALOGUE_SECURISE,
                    onDismissRequest = { if (!envoi) choix = null },
                    title = { Text(if (c.decision == "accepte") "Autoriser la participation ?" else "Refuser la participation ?") },
                    text = { Text(EngagementVoyageEcran.resumeConfirmation(c.e)) },
                    confirmButton = {
                        TextButton(enabled = !envoi, modifier = Modifier.testTag("engagement-confirmer"), onClick = { agir(c) }) { Text(if (c.decision == "accepte") "Autoriser" else "Refuser") }
                    },
                    dismissButton = { TextButton(enabled = !envoi, onClick = { choix = null }) { Text("Retour") } },
                )
            }
        }
    }
}
