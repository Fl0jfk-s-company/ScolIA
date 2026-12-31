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
import fr.scolia.mobile.app.ui.Chargeur
import fr.scolia.mobile.app.ui.DIALOGUE_SECURISE
import fr.scolia.mobile.app.ui.MessageErreur
import fr.scolia.mobile.app.ui.MiseAJour
import fr.scolia.mobile.app.ui.Titre
import fr.scolia.mobile.core.DemandeEdt
import fr.scolia.mobile.core.DemandesEdt
import fr.scolia.mobile.core.ErreurApi
import fr.scolia.mobile.core.EtatConnexion
import fr.scolia.mobile.core.Lecture
import fr.scolia.mobile.core.ResultatDemandeEdt
import fr.scolia.mobile.core.annulerDemandeEdt
import fr.scolia.mobile.core.deciderDemandeEdt
import fr.scolia.mobile.core.fileDemandesEdt
import fr.scolia.mobile.core.mesDemandesEdt
import fr.scolia.mobile.core.repondreEchangeEdt
import kotlinx.coroutines.launch

/** Déclaration de l'écran « Demandes d'emploi du temps » (une ligne dans [RegistreEcrans]). */
val ecranDemandesEdt = EcranDeclare(DemandesEdt.MODULE) { m, c, _ -> EcranDemandesEdt(m, c) }

// Professeur : suivre ses demandes, retirer celle qui n'est pas décidée, répondre à l'échange qu'un collègue propose. Adjoint : accepter
// ou refuser (motif obligatoire) la file. Le serveur refait tous les contrôles à l'acceptation et dit si la modification est appliquée.
// Rien en cache hors ligne.

private fun <T> directEdt(v: T): Lecture<T> = Lecture(v, false, System.currentTimeMillis())

private suspend fun <T> ouvertSinonEdt(vide: T, lire: suspend () -> T): T =
    try { lire() } catch (e: ErreurApi.Interdit) { vide } catch (e: ErreurApi.Introuvable) { vide }

/** (réussi, message à afficher) ; `(false, null)` : session perdue ou mise à jour exigée, déjà traitée. */
private suspend fun tenterEdt(modele: AppModele, bloc: suspend () -> Unit): Pair<Boolean, String?> =
    try {
        bloc()
        true to null
    } catch (e: ErreurApi.NonAuthentifie) {
        modele.sessionPerdue()
        false to null
    } catch (e: ErreurApi.AppliTropAncienne) {
        MiseAJour.exiger(e.message)
        false to null
    } catch (e: ErreurApi.Interdit) {
        false to DemandesEdt.REFUS
    } catch (e: kotlinx.coroutines.CancellationException) {
        throw e
    } catch (e: Exception) {
        false to (e.message ?: "L'envoi n'a pas abouti.")
    }

@Composable
fun EcranDemandesEdt(modele: AppModele, c: EtatConnexion.Connecte) {
    val moi = c.me.userId
    var message by remember { mutableStateOf<String?>(null) }
    var blocage by remember { mutableStateOf<List<String>>(emptyList()) }
    Column(Modifier.verticalScroll(rememberScrollState()), verticalArrangement = Arrangement.spacedBy(8.dp)) {
        Titre("Demandes d'emploi du temps")
        message?.let { Text(it, style = MaterialTheme.typography.titleMedium, modifier = Modifier.testTag("edt-message")) }
        blocage.forEach { Text(it, color = MaterialTheme.colorScheme.error, modifier = Modifier.testTag("edt-blocage")) }
        Chargeur("demandes-edt", modele::sessionPerdue, {
            val file = ouvertSinonEdt(emptyList<DemandeEdt>()) { modele.client!!.fileDemandesEdt() }
            val mes = ouvertSinonEdt(emptyList<DemandeEdt>()) { modele.client!!.mesDemandesEdt() }
            directEdt(Pair(file, DemandesEdt.trier(mes, moi)))
        }) { (file, mes), recharger ->
            if (file.isNotEmpty()) {
                Text("À traiter", style = MaterialTheme.typography.titleMedium)
                file.forEach { d ->
                    CarteDecisionEdt(modele, d, { message = it }, { blocage = it }, recharger)
                }
            }
            Text("Mes demandes", style = MaterialTheme.typography.titleMedium)
            if (mes.isEmpty()) Text(DemandesEdt.AUCUNE, Modifier.testTag("edt-vide"))
            mes.forEach { d -> CarteMaDemandeEdt(modele, d, moi, { message = it }, recharger) }
            if (c.espace.enseigne) {
                NouvelleDemandeEdt(modele, moi, { message = it }, recharger)
            }
        }
    }
}

@Composable
private fun CorpsDemandeEdt(d: DemandeEdt) {
    Text(DemandesEdt.resume(d), style = MaterialTheme.typography.titleSmall)
    d.precisions.forEach { Text(it, style = MaterialTheme.typography.bodyMedium) }
    Text(DemandesEdt.libelleEtat(d.etat), style = MaterialTheme.typography.bodyMedium)
    d.raison?.takeIf { it.isNotBlank() }?.let { Text("Raison : $it", style = MaterialTheme.typography.bodySmall) }
    d.decisionMotif?.takeIf { it.isNotBlank() }?.let { Text("Motif de la décision : $it", style = MaterialTheme.typography.bodySmall) }
}

/** Carte de la file de l'adjoint : accepter en un geste, refuser avec un motif (le professeur le reçoit). */
@Composable
private fun CarteDecisionEdt(
    modele: AppModele,
    d: DemandeEdt,
    surMessage: (String) -> Unit,
    surBlocage: (List<String>) -> Unit,
    recharger: () -> Unit,
) {
    val portee = rememberCoroutineScope()
    var envoi by remember(d.id) { mutableStateOf(false) }
    var erreur by remember(d.id) { mutableStateOf<String?>(null) }
    var refus by remember(d.id) { mutableStateOf(false) }
    var motif by remember(d.id) { mutableStateOf("") }

    fun decider(accepte: Boolean, motifNettoye: String?) {
        envoi = true
        portee.launch {
            erreur = null
            var r: ResultatDemandeEdt? = null
            val (ok, e) = tenterEdt(modele) {
                r = modele.cles.executer(DemandesEdt.intentionDecision(d.id, accepte, motifNettoye), DemandesEdt.FAMILLE_INTENTION) { k ->
                    modele.client!!.deciderDemandeEdt(d.id, accepte, motifNettoye, k)
                }
            }
            envoi = false
            if (ok) {
                r?.let { res ->
                    surMessage(DemandesEdt.libelleDecision(res))
                    surBlocage(if (res.appliquee) emptyList() else res.conflits.map { DemandesEdt.libelleConflit(it) })
                }
                refus = false
                motif = ""
                recharger()
            } else {
                erreur = e
            }
        }
    }

    Card(Modifier.fillMaxWidth().testTag("edt-file-${d.id}")) {
        Column(Modifier.padding(12.dp), verticalArrangement = Arrangement.spacedBy(4.dp)) {
            CorpsDemandeEdt(d)
            MessageErreur(if (refus) null else erreur)
            Button(
                enabled = !envoi,
                onClick = { decider(true, null) },
                modifier = Modifier.fillMaxWidth().heightIn(min = 48.dp).testTag("edt-accepter-${d.id}"),
            ) { Text("Accepter") }
            OutlinedButton(
                enabled = !envoi,
                onClick = { erreur = null; refus = true },
                modifier = Modifier.fillMaxWidth().heightIn(min = 48.dp).testTag("edt-refuser-${d.id}"),
            ) { Text("Refuser") }
        }
    }
    if (refus) {
        val (net, erreurMotif) = DemandesEdt.motifRefus(motif)
        var tente by remember(d.id) { mutableStateOf(false) }
        AlertDialog(
            properties = DIALOGUE_SECURISE,
            onDismissRequest = { if (!envoi) refus = false },
            title = { Text("Refuser cette demande ?") },
            text = {
                Column(verticalArrangement = Arrangement.spacedBy(8.dp)) {
                    Text(DemandesEdt.resume(d))
                    d.precisions.forEach { Text(it, style = MaterialTheme.typography.bodySmall) }
                    OutlinedTextField(
                        motif, { motif = it.take(DemandesEdt.MOTIF_MAX) }, label = { Text("Motif du refus") }, minLines = 2,
                        modifier = Modifier.fillMaxWidth().testTag("edt-motif"),
                    )
                    if (tente && erreurMotif != null) Text(erreurMotif, color = MaterialTheme.colorScheme.error)
                    MessageErreur(erreur)
                }
            },
            confirmButton = {
                TextButton(
                    enabled = !envoi,
                    modifier = Modifier.testTag("edt-refus-confirmer"),
                    onClick = { tente = true; if (net != null) decider(false, net) },
                ) { Text("Refuser") }
            },
            dismissButton = { TextButton(enabled = !envoi, onClick = { refus = false }) { Text("Retour") } },
        )
    }
}

/** Carte d'une demande du professeur : la retirer, ou répondre à l'échange qu'un collègue lui propose. */
@Composable
private fun CarteMaDemandeEdt(
    modele: AppModele,
    d: DemandeEdt,
    moi: String,
    surMessage: (String) -> Unit,
    recharger: () -> Unit,
) {
    val portee = rememberCoroutineScope()
    var envoi by remember(d.id) { mutableStateOf(false) }
    var erreur by remember(d.id) { mutableStateOf<String?>(null) }

    fun agir(message: String, bloc: suspend () -> Unit) {
        envoi = true
        portee.launch {
            erreur = null
            val (ok, e) = tenterEdt(modele, bloc)
            envoi = false
            if (ok) { surMessage(message); recharger() } else erreur = e
        }
    }

    Card(Modifier.fillMaxWidth().testTag("edt-demande-${d.id}")) {
        Column(Modifier.padding(12.dp), verticalArrangement = Arrangement.spacedBy(4.dp)) {
            CorpsDemandeEdt(d)
            MessageErreur(erreur)
            if (DemandesEdt.peutRepondre(d, moi)) {
                Button(
                    enabled = !envoi,
                    modifier = Modifier.fillMaxWidth().heightIn(min = 48.dp).testTag("edt-echange-oui-${d.id}"),
                    onClick = {
                        agir(DemandesEdt.REPONSE_ENVOYEE) {
                            modele.cles.executer(DemandesEdt.intentionEchange(d.id, true), DemandesEdt.FAMILLE_INTENTION) { k -> modele.client!!.repondreEchangeEdt(d.id, true, k) }
                        }
                    },
                ) { Text("Accepter l'échange") }
                OutlinedButton(
                    enabled = !envoi,
                    modifier = Modifier.fillMaxWidth().heightIn(min = 48.dp).testTag("edt-echange-non-${d.id}"),
                    onClick = {
                        agir(DemandesEdt.REPONSE_ENVOYEE) {
                            modele.cles.executer(DemandesEdt.intentionEchange(d.id, false), DemandesEdt.FAMILLE_INTENTION) { k -> modele.client!!.repondreEchangeEdt(d.id, false, k) }
                        }
                    },
                ) { Text("Refuser l'échange") }
            }
            if (DemandesEdt.peutAnnuler(d, moi)) {
                OutlinedButton(
                    enabled = !envoi,
                    modifier = Modifier.fillMaxWidth().heightIn(min = 48.dp).testTag("edt-annuler-${d.id}"),
                    onClick = {
                        agir(DemandesEdt.RETIREE) {
                            modele.cles.executer(DemandesEdt.intentionAnnuler(d.id), DemandesEdt.FAMILLE_INTENTION) { k -> modele.client!!.annulerDemandeEdt(d.id, k) }
                        }
                    },
                ) { Text("Retirer ma demande") }
            }
        }
    }
}
