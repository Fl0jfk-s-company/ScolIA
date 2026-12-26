package fr.scolia.mobile.app.ecrans

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.selection.selectable
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.Button
import androidx.compose.material3.Card
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedButton
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.RadioButton
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.unit.dp
import fr.scolia.mobile.app.AppModele
import fr.scolia.mobile.app.ui.Chargeur
import fr.scolia.mobile.app.ui.DIALOGUE_SECURISE
import fr.scolia.mobile.app.ui.MessageErreur
import fr.scolia.mobile.app.ui.MiseAJour
import fr.scolia.mobile.app.ui.Titre
import fr.scolia.mobile.core.ChampSignalable
import fr.scolia.mobile.core.ErreurApi
import fr.scolia.mobile.core.EtatConnexion
import fr.scolia.mobile.core.Lecture
import fr.scolia.mobile.core.Profil
import fr.scolia.mobile.core.PropositionDossier
import fr.scolia.mobile.core.PropositionsDossier
import fr.scolia.mobile.core.champsSignalables
import fr.scolia.mobile.core.mesPropositionsDossier
import fr.scolia.mobile.core.proposerCorrection
import fr.scolia.mobile.core.retirerProposition
import kotlinx.coroutines.launch

/** Déclaration de l'écran « Corriger le dossier » (une ligne dans [RegistreEcrans]). */
val ecranPropositionsDossier = EcranDeclare(PropositionsDossier.MODULE) { m, c, _ -> EcranPropositionsDossier(m, c) }

// Famille (ou élève majeur) : proposer la correction d'une information du dossier. Une proposition, jamais une modification directe :
// le secrétariat décide. Seuls les champs sans pièce se proposent ici (la pièce se dépose sur le web). Le texte reste à l'écran après
// un échec ; rien en cache hors ligne.

private data class Lu(val champs: List<ChampSignalable>, val libelles: Map<String, String>, val demandes: List<PropositionDossier>)

@Composable
fun EcranPropositionsDossier(modele: AppModele, c: EtatConnexion.Connecte) {
    Column(Modifier.verticalScroll(rememberScrollState()), verticalArrangement = Arrangement.spacedBy(8.dp)) {
        Titre("Corriger le dossier")
        when (c.espace.profil) {
            Profil.ELEVE -> c.me.eleveId?.let { Proposer(modele, it) } ?: Text("Compte élève non lié.")
            else -> AvecEnfants(modele) { e -> Proposer(modele, e.id) }
        }
    }
}

@Composable
private fun Proposer(modele: AppModele, eleveId: String) {
    val portee = rememberCoroutineScope()
    var champ by remember(eleveId) { mutableStateOf<String?>(null) }
    var saisie by remember(eleveId) { mutableStateOf("") }
    var commentaire by remember(eleveId) { mutableStateOf("") }
    var erreurSaisie by remember(eleveId) { mutableStateOf<String?>(null) }
    var confirmer by remember(eleveId) { mutableStateOf(false) }
    var aRetirer by remember(eleveId) { mutableStateOf<PropositionDossier?>(null) }
    var envoi by remember(eleveId) { mutableStateOf(false) }
    var erreur by remember(eleveId) { mutableStateOf<String?>(null) }
    var message by remember(eleveId) { mutableStateOf<String?>(null) }

    Chargeur("propositions-$eleveId", modele::sessionPerdue, {
        val champs = try { modele.client!!.champsSignalables(eleveId) } catch (e: ErreurApi.Interdit) { emptyList() }
        val demandes = try { PropositionsDossier.trier(modele.client!!.mesPropositionsDossier(eleveId)) } catch (e: ErreurApi.Interdit) { emptyList() }
        // Les champs qui exigent une pièce ne se proposent pas ici, mais une demande faite sur le web garde leur libellé.
        Lecture(Lu(PropositionsDossier.demandables(champs), champs.associate { it.code to it.libelle }, demandes), false, System.currentTimeMillis())
    }) { lu, recharger ->
        val libelles = lu.libelles
        val choisi = lu.champs.firstOrNull { it.code == champ }

        fun agir(ok: String, action: suspend () -> Unit) {
            envoi = true
            portee.launch {
                erreur = null
                try {
                    action()
                    if (ok.isNotEmpty()) message = ok
                    confirmer = false
                    aRetirer = null
                    recharger()
                } catch (e: ErreurApi.NonAuthentifie) {
                    modele.sessionPerdue()
                } catch (e: ErreurApi.AppliTropAncienne) {
                    MiseAJour.exiger(e.message)
                } catch (e: ErreurApi.Interdit) {
                    erreur = PropositionsDossier.REFUS
                } catch (e: kotlinx.coroutines.CancellationException) {
                    throw e
                } catch (e: Exception) {
                    erreur = e.message ?: "L'opération n'a pas abouti."
                } finally {
                    envoi = false
                }
            }
        }

        message?.let { Text(it, Modifier.testTag("propositions-message")) }
        Text("Mes demandes", style = MaterialTheme.typography.titleMedium)
        if (lu.demandes.isEmpty()) Text(PropositionsDossier.AUCUNE_DEMANDE, Modifier.testTag("propositions-vide"))
        lu.demandes.forEach { p ->
            Card(Modifier.fillMaxWidth().testTag("proposition-${p.id}")) {
                Column(Modifier.padding(12.dp), verticalArrangement = Arrangement.spacedBy(2.dp)) {
                    Text(PropositionsDossier.titre(p, libelles), style = MaterialTheme.typography.titleSmall)
                    Text(PropositionsDossier.detail(p), style = MaterialTheme.typography.bodySmall)
                    PropositionsDossier.precision(p)?.let { Text(it, style = MaterialTheme.typography.bodySmall) }
                    if (PropositionsDossier.retirable(p)) {
                        OutlinedButton(enabled = !envoi, onClick = { erreur = null; aRetirer = p }, modifier = Modifier.fillMaxWidth().heightIn(min = 48.dp).testTag("proposition-retirer-${p.id}")) { Text("Retirer ma demande") }
                    }
                }
            }
        }

        Text("Proposer une correction", style = MaterialTheme.typography.titleMedium)
        if (lu.champs.isEmpty()) {
            Text(PropositionsDossier.AUCUN_CHAMP, Modifier.testTag("propositions-aucun-champ"))
        } else {
            Text("Quelle information ?")
            lu.champs.forEach { ch ->
                Row(
                    Modifier.fillMaxWidth().heightIn(min = 48.dp).selectable(choisi?.code == ch.code, role = Role.RadioButton) { champ = ch.code; saisie = ""; erreurSaisie = null; message = null },
                    verticalAlignment = Alignment.CenterVertically,
                ) {
                    RadioButton(selected = choisi?.code == ch.code, onClick = null)
                    Text(ch.libelle, Modifier.padding(start = 8.dp))
                }
            }
            if (choisi != null) {
                if (PropositionsDossier.forme(choisi.code) == PropositionsDossier.Forme.SEXE) {
                    listOf("M" to "Masculin", "F" to "Féminin").forEach { (v, l) ->
                        Row(Modifier.fillMaxWidth().heightIn(min = 48.dp).selectable(saisie == v, role = Role.RadioButton) { saisie = v; erreurSaisie = null }, verticalAlignment = Alignment.CenterVertically) {
                            RadioButton(selected = saisie == v, onClick = null)
                            Text(l, Modifier.padding(start = 8.dp))
                        }
                    }
                } else {
                    OutlinedTextField(
                        saisie, { saisie = it.take(PropositionsDossier.VALEUR_MAX); erreurSaisie = null }, label = { Text("Nouvelle valeur") },
                        supportingText = { PropositionsDossier.aide(choisi.code)?.let { Text(it) } },
                        modifier = Modifier.fillMaxWidth().testTag("propositions-valeur"),
                    )
                }
                OutlinedTextField(
                    commentaire, { commentaire = it.take(PropositionsDossier.COMMENTAIRE_MAX) }, label = { Text("Précision (facultatif)") }, minLines = 2,
                    modifier = Modifier.fillMaxWidth().testTag("propositions-precision"),
                )
                erreurSaisie?.let { Text(it, color = MaterialTheme.colorScheme.error) }
            }
            Text(PropositionsDossier.MENTION, style = MaterialTheme.typography.bodySmall)
            MessageErreur(erreur)
            Button(
                enabled = !envoi && choisi != null,
                onClick = {
                    val (v, e) = PropositionsDossier.valeur(choisi!!.code, saisie)
                    erreurSaisie = e
                    if (v != null) { erreur = null; confirmer = true }
                },
                modifier = Modifier.fillMaxWidth().heightIn(min = 48.dp).testTag("propositions-envoyer"),
            ) { Text("Envoyer la demande") }
        }

        if (confirmer && choisi != null) {
            AlertDialog(
                properties = DIALOGUE_SECURISE,
                onDismissRequest = { if (!envoi) confirmer = false },
                title = { Text("Envoyer cette demande ?") },
                text = {
                    Column(verticalArrangement = Arrangement.spacedBy(4.dp)) {
                        Text("${choisi.libelle} : ${saisie.trim()}", style = MaterialTheme.typography.titleSmall)
                        Text("Le secrétariat vérifiera avant de modifier le dossier.", style = MaterialTheme.typography.bodySmall)
                        MessageErreur(erreur)
                    }
                },
                confirmButton = {
                    TextButton(enabled = !envoi, modifier = Modifier.testTag("propositions-confirmer"), onClick = {
                        val v = PropositionsDossier.valeur(choisi.code, saisie).first
                        if (v != null) {
                            val corps = PropositionsDossier.corps(choisi.code, v, commentaire)
                            agir("") {
                                val r = modele.cles.executer(PropositionsDossier.intention(eleveId, corps), PropositionsDossier.famille(eleveId)) { k -> modele.client!!.proposerCorrection(eleveId, corps, k) }
                                message = PropositionsDossier.messageDepot(r)
                                saisie = ""
                                commentaire = ""
                                champ = null
                            }
                        }
                    }) { Text("Envoyer") }
                },
                dismissButton = { TextButton(enabled = !envoi, onClick = { confirmer = false }) { Text("Retour") } },
            )
        }
        aRetirer?.let { p ->
            AlertDialog(
                properties = DIALOGUE_SECURISE,
                onDismissRequest = { if (!envoi) aRetirer = null },
                title = { Text("Retirer cette demande ?") },
                text = {
                    Column(verticalArrangement = Arrangement.spacedBy(4.dp)) {
                        Text(PropositionsDossier.titre(p, libelles))
                        MessageErreur(erreur)
                    }
                },
                confirmButton = {
                    TextButton(enabled = !envoi, modifier = Modifier.testTag("proposition-retirer-confirmer"), onClick = {
                        agir(PropositionsDossier.RETRAIT) { modele.cles.executer(PropositionsDossier.intentionRetrait(p.id)) { k -> modele.client!!.retirerProposition(p.id, k) } }
                    }) { Text("Retirer") }
                },
                dismissButton = { TextButton(enabled = !envoi, onClick = { aRetirer = null }) { Text("Retour") } },
            )
        }
    }
}
