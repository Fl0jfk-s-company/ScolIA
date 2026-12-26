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
import fr.scolia.mobile.core.DesignationAAccepter
import fr.scolia.mobile.core.ErreurApi
import fr.scolia.mobile.core.Lecture
import fr.scolia.mobile.core.RepartitionsPaiement
import fr.scolia.mobile.core.accepterDesignation
import fr.scolia.mobile.core.designationsAAccepter
import fr.scolia.mobile.core.refuserDesignation
import kotlinx.coroutines.launch

/** Déclaration de l'écran « Répartition de paiement » (une ligne dans [RegistreEcrans]). */
val ecranRepartitionsPaiement = EcranDeclare(RepartitionsPaiement.MODULE) { m, _, _ -> EcranRepartitionsPaiement(m) }

// « Répartition de paiement » (socle 24, famille) : accepter ou refuser un changement de payeur qui attend la réponse du payeur
// désigné. Le serveur cloisonne (seulement ses parts, le nombre des autres payeurs) et juge tout. Rien en cache hors ligne.

private data class Reponse(val d: DesignationAAccepter, val accepte: Boolean)

@Composable
fun EcranRepartitionsPaiement(modele: AppModele) {
    val portee = rememberCoroutineScope()
    var reponse by remember { mutableStateOf<Reponse?>(null) }
    var envoi by remember { mutableStateOf(false) }
    var message by remember { mutableStateOf<String?>(null) }
    var succes by remember { mutableStateOf(false) }

    Column(Modifier.verticalScroll(rememberScrollState()), verticalArrangement = Arrangement.spacedBy(8.dp)) {
        Titre("Répartition de paiement")
        Chargeur("repartitions-paiement", modele::sessionPerdue, {
            val l = try { RepartitionsPaiement.trier(modele.client!!.designationsAAccepter()) } catch (e: ErreurApi.Interdit) { emptyList() }
            Lecture(l, false, System.currentTimeMillis())
        }) { liste, recharger ->
            fun agir(r: Reponse) {
                envoi = true
                portee.launch {
                    message = null
                    try {
                        val groupe = r.d.groupeId
                        val res = if (r.accepte) {
                            modele.cles.executer(RepartitionsPaiement.intention("accepter", groupe)) { k -> modele.client!!.accepterDesignation(groupe, k) }
                        } else {
                            modele.cles.executer(RepartitionsPaiement.intention("refuser", groupe)) { k -> modele.client!!.refuserDesignation(groupe, k) }
                        }
                        succes = true
                        message = RepartitionsPaiement.phraseReponse(r.accepte, res.statut)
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
                        reponse = null
                    }
                }
            }

            if (succes) message?.let { Text(it, Modifier.testTag("repartition-succes")) } else MessageErreur(message)
            if (liste.isEmpty()) Text(RepartitionsPaiement.AUCUNE, Modifier.testTag("repartitions-vide"))
            liste.forEach { d ->
                Card(Modifier.fillMaxWidth().testTag("repartition-${d.groupeId}")) {
                    Column(Modifier.padding(16.dp), verticalArrangement = Arrangement.spacedBy(4.dp)) {
                        Text(RepartitionsPaiement.titre(d), style = MaterialTheme.typography.titleMedium)
                        d.mesParts.forEach { Text("Votre part : ${RepartitionsPaiement.pourcentage(it.partBps)} (${it.libelle})") }
                        Text(RepartitionsPaiement.phraseAutresPayeurs(d.autresPayeurs), style = MaterialTheme.typography.bodySmall)
                        Button(enabled = !envoi, onClick = { reponse = Reponse(d, true) }, modifier = Modifier.fillMaxWidth().heightIn(min = 48.dp).testTag("repartition-accepter-${d.groupeId}")) { Text("Accepter") }
                        OutlinedButton(enabled = !envoi, onClick = { reponse = Reponse(d, false) }, modifier = Modifier.fillMaxWidth().heightIn(min = 48.dp).testTag("repartition-refuser-${d.groupeId}")) { Text("Refuser") }
                    }
                }
            }
            Text(RepartitionsPaiement.MENTION_WEB, style = MaterialTheme.typography.bodySmall, color = MaterialTheme.colorScheme.onSurfaceVariant)

            reponse?.let { r ->
                AlertDialog(
                    properties = DIALOGUE_SECURISE,
                    onDismissRequest = { if (!envoi) reponse = null },
                    title = { Text(if (r.accepte) "Accepter la répartition ?" else "Refuser la répartition ?") },
                    text = { Text(if (r.accepte) RepartitionsPaiement.CONFIRMER_ACCEPTER else RepartitionsPaiement.CONFIRMER_REFUSER) },
                    confirmButton = {
                        TextButton(enabled = !envoi, modifier = Modifier.testTag("repartition-confirmer"), onClick = { agir(r) }) { Text(if (r.accepte) "Accepter" else "Refuser") }
                    },
                    dismissButton = { TextButton(enabled = !envoi, onClick = { reponse = null }) { Text("Retour") } },
                )
            }
        }
    }
}
