package fr.scolia.mobile.app.ecrans

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.FilterChip
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedButton
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateMapOf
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
import fr.scolia.mobile.app.ui.Ligne
import fr.scolia.mobile.app.ui.MiseAJour
import fr.scolia.mobile.app.ui.Titre
import fr.scolia.mobile.core.Achats
import fr.scolia.mobile.core.CommandeAchat
import fr.scolia.mobile.core.DetailCommandeAchat
import fr.scolia.mobile.core.ErreurApi
import fr.scolia.mobile.core.Lecture
import fr.scolia.mobile.core.commandesAchats
import fr.scolia.mobile.core.detailCommandeAchat
import fr.scolia.mobile.core.recevoirCommandeAchat
import kotlinx.coroutines.launch
import java.time.LocalDate
import java.time.ZoneId

/** Déclaration de l'écran « Réceptions » (une ligne dans [RegistreEcrans]). */
val ecranAchats = EcranDeclare(Achats.MODULE) { m, _, _ -> EcranReceptionsAchats(m) }

// Réceptions d'achats (socle 48, CG-M1, lot CG4) : les commandes émises ou reçues en partie, avec « tout reçu conforme ».
// Le serveur décide de tout (droit `achats.receptionner`, alertes). Les écarts et livraisons partielles, la saisie des
// commandes, les factures et les paiements restent sur le web. Les demandes d'achat sont dans leur propre module.

private fun <T> directAchats(v: T): Lecture<T> = Lecture(v, false, System.currentTimeMillis())

private suspend fun <T> ouvertSinon(vide: T, lire: suspend () -> T): T =
    try { lire() } catch (e: ErreurApi.Interdit) { vide } catch (e: ErreurApi.Introuvable) { vide }

@Composable
fun EcranReceptionsAchats(modele: AppModele) {
    var version by remember { mutableIntStateOf(0) }
    var message by remember { mutableStateOf<String?>(null) }
    val fini: (String?) -> Unit = { message = it; version++ }
    Column(Modifier.verticalScroll(rememberScrollState()), verticalArrangement = Arrangement.spacedBy(8.dp)) {
        message?.let { Text(it, style = MaterialTheme.typography.bodySmall, color = MaterialTheme.colorScheme.error) }
        Chargeur("achats-commandes-$version", modele::sessionPerdue, {
            directAchats(ouvertSinon(emptyList<CommandeAchat>()) { modele.client!!.commandesAchats("emise") + modele.client!!.commandesAchats("partielle") })
        }) { l, _ ->
            Titre("Commandes à réceptionner")
            val a = l.filter { Achats.receptionnable(it) }
            if (a.isEmpty()) Text("Aucune commande à réceptionner.")
            a.forEach { c -> CommandeVue(modele, c, fini) }
        }
        Text("Les commandes, factures et paiements se font sur le web.", style = MaterialTheme.typography.bodySmall)
    }
}

@Composable
private fun CommandeVue(modele: AppModele, c: CommandeAchat, termine: (String?) -> Unit) {
    var envoi by remember(c.id) { mutableStateOf(false) }
    var dialogue by remember(c.id) { mutableStateOf(false) }
    val portee = rememberCoroutineScope()
    Ligne(c.objet, "${c.numero} · ${c.fournisseurNom}", Achats.libelleEtat(c.etat))
    c.dateLivraisonPrevue?.let { Text("Livraison prévue le ${Achats.jour(it)}", style = MaterialTheme.typography.bodySmall) }
    OutlinedButton(
        enabled = !envoi,
        modifier = Modifier.fillMaxWidth().heightIn(min = 48.dp).testTag("achat-recu-${c.id}"),
        onClick = { dialogue = true },
    ) { Text("Tout reçu conforme") }
    EcartsVue(modele, c, termine)
    if (dialogue) {
        AlertDialog(
            properties = DIALOGUE_SECURISE,
            onDismissRequest = { if (!envoi) dialogue = false },
            title = { Text("Réception de ${c.numero}") },
            text = { Text("Confirmer que tout ce qui restait à recevoir est arrivé, conforme ? Pour un écart, utiliser « Saisir un écart ».") },
            confirmButton = {
                TextButton(
                    enabled = !envoi,
                    onClick = {
                        envoi = true
                        portee.launch {
                            var retour: String? = null
                            try {
                                val detail = modele.client!!.detailCommandeAchat(c.id)
                                val jour = LocalDate.now(ZoneId.of("Europe/Paris")).toString()
                                val corps = Achats.receptionComplete(detail, jour)
                                if (corps == null) {
                                    retour = "Rien ne reste à recevoir sur cette commande."
                                } else {
                                    val r = modele.cles.executer(Achats.intention("recu", c.id)) { k -> modele.client!!.recevoirCommandeAchat(c.id, corps, k) }
                                    if (r.alertes.isNotEmpty()) retour = r.alertes.joinToString(" ")
                                }
                            } catch (e: ErreurApi.NonAuthentifie) {
                                modele.sessionPerdue()
                            } catch (e: ErreurApi.AppliTropAncienne) {
                                MiseAJour.exiger(e.message)
                            } catch (e: kotlinx.coroutines.CancellationException) {
                                throw e
                            } catch (e: Exception) {
                                retour = e.message ?: "La réception n'a pas été enregistrée."
                            }
                            envoi = false
                            dialogue = false
                            termine(retour)
                        }
                    },
                ) { Text("Confirmer") }
            },
            dismissButton = { TextButton(enabled = !envoi, onClick = { dialogue = false }) { Text("Annuler") } },
        )
    }
    HorizontalDivider()
}

/** Réception avec écarts : quantités reçues conformes et en écart par ligne, une nature d'écart, un commentaire. */
@Composable
private fun EcartsVue(modele: AppModele, c: CommandeAchat, termine: (String?) -> Unit) {
    var detail by remember(c.id) { mutableStateOf<DetailCommandeAchat?>(null) }
    var envoi by remember(c.id) { mutableStateOf(false) }
    var nature by remember(c.id) { mutableStateOf<String?>(null) }
    var commentaire by remember(c.id) { mutableStateOf("") }
    val conformes = remember(c.id) { mutableStateMapOf<String, String>() }
    val ecarts = remember(c.id) { mutableStateMapOf<String, String>() }
    val portee = rememberCoroutineScope()
    val jour = LocalDate.now(ZoneId.of("Europe/Paris")).toString()
    OutlinedButton(
        enabled = !envoi,
        modifier = Modifier.fillMaxWidth().heightIn(min = 48.dp).testTag("achat-ecarts-${c.id}"),
        onClick = {
            envoi = true
            portee.launch {
                var retour: String? = null
                try {
                    val d = modele.client!!.detailCommandeAchat(c.id)
                    Achats.saisiesInitiales(d).forEach { conformes[it.ligneId] = it.conforme; ecarts[it.ligneId] = it.ecart }
                    if (Achats.saisiesInitiales(d).isEmpty()) retour = "Rien ne reste à recevoir sur cette commande." else detail = d
                } catch (e: ErreurApi.NonAuthentifie) {
                    modele.sessionPerdue()
                } catch (e: kotlinx.coroutines.CancellationException) {
                    throw e
                } catch (e: Exception) {
                    retour = e.message ?: "La commande n'a pas pu être lue."
                }
                envoi = false
                if (retour != null) termine(retour)
            }
        },
    ) { Text("Saisir un écart") }
    val d = detail
    if (d != null) {
        val saisies = Achats.saisiesInitiales(d).map { Achats.SaisieLigne(it.ligneId, conformes[it.ligneId] ?: "", ecarts[it.ligneId] ?: "") }
        val corps = Achats.receptionAvecEcarts(saisies, nature, commentaire, jour)
        AlertDialog(
            properties = DIALOGUE_SECURISE,
            onDismissRequest = { if (!envoi) detail = null },
            title = { Text("Réception de ${c.numero}") },
            text = {
                Column(Modifier.verticalScroll(rememberScrollState()), verticalArrangement = Arrangement.spacedBy(8.dp)) {
                    d.lignes.filter { it.resteARecevoir > 0 }.forEach { l ->
                        Text("${l.designation} : reste ${l.resteARecevoir} ${l.unite}".trim())
                        OutlinedTextField(
                            conformes[l.id].orEmpty(), { conformes[l.id] = it.filter(Char::isDigit).take(5) },
                            label = { Text("Reçu conforme") }, singleLine = true,
                            modifier = Modifier.fillMaxWidth().testTag("achat-conforme-${l.id}"),
                        )
                        OutlinedTextField(
                            ecarts[l.id].orEmpty(), { ecarts[l.id] = it.filter(Char::isDigit).take(5) },
                            label = { Text("En écart") }, singleLine = true,
                            modifier = Modifier.fillMaxWidth().testTag("achat-ecart-${l.id}"),
                        )
                    }
                    Text("Nature de l'écart (si écart)", style = MaterialTheme.typography.bodySmall)
                    Achats.NATURES_ECART.forEach { (code, libelle) ->
                        FilterChip(selected = nature == code, onClick = { nature = if (nature == code) null else code }, label = { Text(libelle) })
                    }
                    OutlinedTextField(
                        commentaire, { commentaire = it.take(500) },
                        label = { Text("Commentaire (facultatif)") },
                        modifier = Modifier.fillMaxWidth().testTag("achat-commentaire"),
                    )
                }
            },
            confirmButton = {
                TextButton(
                    enabled = !envoi && corps != null,
                    onClick = {
                        val b = corps ?: return@TextButton
                        envoi = true
                        portee.launch {
                            var retour: String? = null
                            try {
                                val r = modele.cles.executer(Achats.intention("ecarts", c.id)) { k -> modele.client!!.recevoirCommandeAchat(c.id, b, k) }
                                if (r.alertes.isNotEmpty()) retour = r.alertes.joinToString(" ")
                            } catch (e: ErreurApi.NonAuthentifie) {
                                modele.sessionPerdue()
                            } catch (e: ErreurApi.AppliTropAncienne) {
                                MiseAJour.exiger(e.message)
                            } catch (e: kotlinx.coroutines.CancellationException) {
                                throw e
                            } catch (e: Exception) {
                                retour = e.message ?: "La réception n'a pas été enregistrée."
                            }
                            envoi = false
                            detail = null
                            termine(retour)
                        }
                    },
                ) { Text("Enregistrer") }
            },
            dismissButton = { TextButton(enabled = !envoi, onClick = { detail = null }) { Text("Annuler") } },
        )
    }
}
