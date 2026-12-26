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
import androidx.compose.material3.FilterChip
import androidx.compose.material3.HorizontalDivider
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
import fr.scolia.mobile.app.ui.dateFr
import fr.scolia.mobile.core.AccordCredit
import fr.scolia.mobile.core.ErreurApi
import fr.scolia.mobile.core.FacturesFamille
import fr.scolia.mobile.core.Lecture
import fr.scolia.mobile.core.PlanApurement
import fr.scolia.mobile.core.PlansPaiement
import fr.scolia.mobile.core.demanderPlan
import fr.scolia.mobile.core.mesAccordsCredit
import fr.scolia.mobile.core.mesPlansApurement
import fr.scolia.mobile.core.refuserPlan
import fr.scolia.mobile.core.signerPlan
import kotlinx.coroutines.launch

/** Déclaration de l'écran « Plan de paiement » (une ligne dans [RegistreEcrans]). */
val ecranPlansPaiement = EcranDeclare(PlansPaiement.MODULE) { m, _, _ -> EcranPlansPaiement(m) }

// « Plan de paiement » (socle 25, P6b, famille) : demander un paiement en mensualités, lire le texte exact d'un plan proposé,
// le signer (empreinte du texte lu) ou le refuser. Le serveur juge tout (payeur du foyer, montant, échéancier). Rien en cache.

private data class PlansLus(val plans: List<PlanApurement>, val foyers: List<AccordCredit>)

private sealed interface GestePlan {
    data class Signer(val p: PlanApurement) : GestePlan
    data class Refuser(val p: PlanApurement) : GestePlan
}

@Composable
fun EcranPlansPaiement(modele: AppModele) {
    val portee = rememberCoroutineScope()
    var geste by remember { mutableStateOf<GestePlan?>(null) }
    var envoi by remember { mutableStateOf(false) }
    var message by remember { mutableStateOf<String?>(null) }
    var foyer by remember { mutableStateOf<String?>(null) }
    var nb by remember { mutableStateOf("") }
    var premiere by remember { mutableStateOf("") }
    val succes = setOf(PlansPaiement.DEMANDEE, PlansPaiement.SIGNE, PlansPaiement.REFUSE)

    Column(Modifier.verticalScroll(rememberScrollState()), verticalArrangement = Arrangement.spacedBy(8.dp)) {
        Titre("Plan de paiement")
        Chargeur("plans-paiement", modele::sessionPerdue, {
            val client = modele.client!!
            val foyers = try { client.mesAccordsCredit() } catch (e: ErreurApi.Interdit) { emptyList() }
            Lecture(PlansLus(PlansPaiement.visibles(client.mesPlansApurement()), foyers), false, System.currentTimeMillis())
        }) { lus, recharger ->
            fun agir(ok: String, action: suspend () -> Unit) {
                envoi = true
                portee.launch {
                    message = null
                    try {
                        action()
                        message = ok
                        recharger()
                    } catch (e: ErreurApi.NonAuthentifie) {
                        modele.sessionPerdue()
                    } catch (e: ErreurApi.AppliTropAncienne) {
                        MiseAJour.exiger(e.message)
                    } catch (e: kotlinx.coroutines.CancellationException) {
                        throw e
                    } catch (e: Exception) {
                        message = e.message ?: "L'opération n'a pas abouti."
                    } finally {
                        envoi = false
                        geste = null
                    }
                }
            }

            MessageErreur(message?.takeIf { it !in succes })
            message?.takeIf { it in succes }?.let { Text(it, Modifier.testTag("plan-succes")) }
            if (lus.plans.isEmpty()) Text(PlansPaiement.AUCUN, Modifier.testTag("plans-vide"))
            lus.plans.forEach { p ->
                Card(Modifier.fillMaxWidth().testTag("plan-${p.id}")) {
                    Column(Modifier.padding(16.dp), verticalArrangement = Arrangement.spacedBy(4.dp)) {
                        Text("${FacturesFamille.euros(p.totalCentimes)} en ${p.nbEcheances} mensualités — ${p.foyer}", style = MaterialTheme.typography.titleMedium)
                        Text(PlansPaiement.libelleStatut(p.statut))
                        p.echeances.forEach { Text("${dateFr(it.dateEcheance)} : ${FacturesFamille.euros(it.montantCentimes)}", color = MaterialTheme.colorScheme.onSurfaceVariant) }
                        if (PlansPaiement.aSigner(p)) {
                            HorizontalDivider()
                            Text(p.texte, Modifier.testTag("plan-texte-${p.id}"), style = MaterialTheme.typography.bodyMedium)
                            Text(PlansPaiement.MENTION_SIGNATURE, style = MaterialTheme.typography.bodySmall)
                            Button(enabled = !envoi, onClick = { geste = GestePlan.Signer(p) }, modifier = Modifier.fillMaxWidth().heightIn(min = 48.dp).testTag("plan-signer-${p.id}")) { Text("Je signe ce plan") }
                            OutlinedButton(enabled = !envoi, onClick = { geste = GestePlan.Refuser(p) }, modifier = Modifier.fillMaxWidth().heightIn(min = 48.dp).testTag("plan-refuser-${p.id}")) { Text("Je refuse") }
                        }
                    }
                }
            }
            if (lus.foyers.isNotEmpty()) {
                HorizontalDivider()
                Text("Demander un plan", style = MaterialTheme.typography.titleMedium)
                Text(PlansPaiement.MENTION_DEMANDE, style = MaterialTheme.typography.bodyMedium)
                val choisi = foyer ?: lus.foyers.first().foyerId
                if (lus.foyers.size > 1) lus.foyers.forEach { f ->
                    FilterChip(selected = choisi == f.foyerId, onClick = { foyer = f.foyerId }, label = { Text(f.foyer) }, modifier = Modifier.heightIn(min = 48.dp))
                }
                OutlinedTextField(nb, { nb = it }, label = { Text("Nombre de mensualités (${PlansPaiement.MENSUALITES_MIN} à ${PlansPaiement.MENSUALITES_MAX})") }, singleLine = true, modifier = Modifier.fillMaxWidth().testTag("plan-nb"))
                OutlinedTextField(premiere, { premiere = it }, label = { Text("Première mensualité (AAAA-MM-JJ)") }, singleLine = true, modifier = Modifier.fillMaxWidth().testTag("plan-premiere"))
                val saisie = PlansPaiement.saisie(choisi, nb, premiere)
                Button(enabled = !envoi && saisie != null, modifier = Modifier.fillMaxWidth().heightIn(min = 48.dp).testTag("plan-demander"), onClick = {
                    saisie?.let { s ->
                        agir(PlansPaiement.DEMANDEE) {
                            modele.cles.executer(PlansPaiement.intention("demander", "${s.foyerId}:${s.nbEcheances}:${s.premiereEcheance}")) { k -> modele.client!!.demanderPlan(s, k) }
                            nb = ""
                            premiere = ""
                        }
                    }
                }) { Text("Demander un plan") }
            }

            when (val g = geste) {
                null -> Unit
                is GestePlan.Signer -> AlertDialog(
                    properties = DIALOGUE_SECURISE,
                    onDismissRequest = { if (!envoi) geste = null },
                    title = { Text("Signer ce plan ?") },
                    text = { Text("${FacturesFamille.euros(g.p.totalCentimes)} en ${g.p.nbEcheances} mensualités. ${PlansPaiement.MENTION_SIGNATURE}") },
                    confirmButton = {
                        TextButton(enabled = !envoi, modifier = Modifier.testTag("plan-confirmer-signature"), onClick = {
                            agir(PlansPaiement.SIGNE) {
                                modele.cles.executer(PlansPaiement.intention("signer", g.p.id)) { k -> modele.client!!.signerPlan(g.p, k) }
                            }
                        }) { Text("Signer") }
                    },
                    dismissButton = { TextButton(enabled = !envoi, onClick = { geste = null }) { Text("Retour") } },
                )
                is GestePlan.Refuser -> AlertDialog(
                    properties = DIALOGUE_SECURISE,
                    onDismissRequest = { if (!envoi) geste = null },
                    title = { Text("Refuser ce plan ?") },
                    text = { Text("Le plan sera refusé ; vous pourrez en demander un autre.") },
                    confirmButton = {
                        TextButton(enabled = !envoi, modifier = Modifier.testTag("plan-confirmer-refus"), onClick = {
                            agir(PlansPaiement.REFUSE) {
                                modele.cles.executer(PlansPaiement.intention("refuser", g.p.id)) { k -> modele.client!!.refuserPlan(g.p.id, k) }
                            }
                        }) { Text("Refuser") }
                    },
                    dismissButton = { TextButton(enabled = !envoi, onClick = { geste = null }) { Text("Retour") } },
                )
            }
        }
    }
}
