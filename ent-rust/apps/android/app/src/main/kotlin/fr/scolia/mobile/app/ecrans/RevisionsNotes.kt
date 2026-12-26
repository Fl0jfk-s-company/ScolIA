package fr.scolia.mobile.app.ecrans

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.AlertDialog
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
import fr.scolia.mobile.app.ui.Ligne
import fr.scolia.mobile.app.ui.MessageErreur
import fr.scolia.mobile.app.ui.MiseAJour
import fr.scolia.mobile.app.ui.Titre
import fr.scolia.mobile.app.ui.dateFr
import fr.scolia.mobile.core.ErreurApi
import fr.scolia.mobile.core.EtatConnexion
import fr.scolia.mobile.core.EvaluationRevisable
import fr.scolia.mobile.core.FamilleEvaluations
import fr.scolia.mobile.core.Lecture
import fr.scolia.mobile.core.Profil
import fr.scolia.mobile.core.RevisionNote
import fr.scolia.mobile.core.RevisionSaisie
import fr.scolia.mobile.core.RevisionsNotes
import fr.scolia.mobile.core.demanderRevision
import fr.scolia.mobile.core.periodesReleve
import fr.scolia.mobile.core.releveExplique
import fr.scolia.mobile.core.retirerRevision
import fr.scolia.mobile.core.revisionsEleve
import kotlinx.coroutines.launch
import java.time.LocalDate

/** Déclaration de l'écran « Réviser une note » (une ligne dans [RegistreEcrans]). */
val ecranRevisionsNotes = EcranDeclare(RevisionsNotes.MODULE) { m, c, _ -> EcranRevisionsNotes(m, c) }

// « Réviser une note » (socle 21 V7, élève et famille) : envoyer au professeur une demande de révision d'une note publiée,
// lire sa réponse, retirer une demande ouverte. Le serveur juge tout (lien, droit aux notes, note publiée, une demande ouverte
// par évaluation, longueur). Lu à chaque ouverture, jamais gardé hors ligne.

@Composable
fun EcranRevisionsNotes(modele: AppModele, c: EtatConnexion.Connecte) {
    Column(Modifier.verticalScroll(rememberScrollState()), verticalArrangement = Arrangement.spacedBy(8.dp)) {
        Titre("Réviser une note")
        when (c.espace.profil) {
            Profil.ELEVE -> c.me.eleveId?.let { RevisionsEleve(modele, it) } ?: Text("Compte élève non lié.")
            Profil.FAMILLE -> AvecEnfants(modele) { e ->
                if (e.peutVoirNotes) RevisionsEleve(modele, e.id) else Text("Votre compte n'a pas accès aux notes de cet enfant.")
            }
            else -> Text("Information non disponible.")
        }
    }
}

private data class RevisionsLues(val revisions: List<RevisionNote>, val demandables: List<EvaluationRevisable>)

@Composable
private fun RevisionsEleve(modele: AppModele, eleveId: String) {
    val client = modele.client!!
    val portee = rememberCoroutineScope()
    var cible by remember(eleveId) { mutableStateOf<EvaluationRevisable?>(null) }
    var retrait by remember(eleveId) { mutableStateOf<RevisionNote?>(null) }
    var texte by remember(eleveId) { mutableStateOf("") }
    var envoi by remember(eleveId) { mutableStateOf(false) }
    var message by remember(eleveId) { mutableStateOf<String?>(null) }

    Chargeur("revisions-$eleveId", modele::sessionPerdue, {
        val revisions = RevisionsNotes.trier(client.revisionsEleve(eleveId))
        // La période du jour : les notes publiées qui n'ont pas encore de demande ouverte et que le serveur dit révisables.
        val periodes = try { client.periodesReleve() } catch (e: ErreurApi.Interdit) { emptyList() }
        val periode = FamilleEvaluations.periodeParDefaut(periodes, LocalDate.now().toString())
        val demandables = periode?.let { RevisionsNotes.demandables(client.releveExplique(eleveId, it.id), revisions) } ?: emptyList()
        Lecture(RevisionsLues(revisions, demandables), false, System.currentTimeMillis())
    }) { lues, recharger ->
        fun agir(succes: String, action: suspend () -> Unit) {
            envoi = true
            portee.launch {
                message = null
                try {
                    action()
                    message = succes
                    texte = ""
                    cible = null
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
                    // Après un échec, la demande reste ouverte avec son texte : rien n'est à réécrire.
                    envoi = false
                    retrait = null
                }
            }
        }

        MessageErreur(message?.takeIf { it != RevisionsNotes.DEMANDEE && it != RevisionsNotes.RETIREE })
        message?.takeIf { it == RevisionsNotes.DEMANDEE || it == RevisionsNotes.RETIREE }?.let { Text(it, Modifier.testTag("revision-succes")) }

        Text("Notes que vous pouvez soumettre à révision", style = MaterialTheme.typography.titleMedium)
        if (lues.demandables.isEmpty()) Text(RevisionsNotes.AUCUNE_POSSIBLE, Modifier.testTag("revision-aucune-possible"))
        lues.demandables.forEach { ev ->
            OutlinedButton(
                enabled = !envoi, onClick = { texte = ""; message = null; cible = ev },
                modifier = Modifier.fillMaxWidth().heightIn(min = 48.dp).testTag("revision-demander-${ev.evaluationId}"),
            ) { Text("${ev.titre} · ${ev.matiere} · ${dateFr(ev.dateEval)}") }
        }
        HorizontalDivider()

        Text("Vos demandes", style = MaterialTheme.typography.titleMedium)
        if (lues.revisions.isEmpty()) Text(RevisionsNotes.AUCUNE, Modifier.testTag("revision-vide"))
        lues.revisions.forEach { r ->
            Ligne(r.evaluationTitre, "${r.matiereLibelle} · ${RevisionsNotes.libelleEtat(r.etat)}")
            Text(r.message, style = MaterialTheme.typography.bodyMedium)
            r.reponse?.takeIf { it.isNotBlank() }?.let { Text("Réponse : $it", Modifier.testTag("revision-reponse-${r.id}"), style = MaterialTheme.typography.bodyMedium) }
            if (RevisionsNotes.retirable(r)) {
                OutlinedButton(
                    enabled = !envoi, onClick = { retrait = r },
                    modifier = Modifier.fillMaxWidth().heightIn(min = 48.dp).testTag("revision-retirer-${r.id}"),
                ) { Text("Retirer la demande") }
            }
            HorizontalDivider()
        }

        cible?.let { ev ->
            AlertDialog(
                properties = DIALOGUE_SECURISE,
                onDismissRequest = { if (!envoi) cible = null },
                title = { Text("Demander une révision") },
                text = {
                    Column(verticalArrangement = Arrangement.spacedBy(8.dp)) {
                        Text("${ev.titre} · ${ev.matiere}. Votre message est envoyé au professeur du cours.")
                        OutlinedTextField(
                            texte, { texte = it },
                            label = { Text("Ce qui vous semble à revoir") },
                            supportingText = { Text("${texte.trim().length}/${RevisionsNotes.MESSAGE_MAX}") },
                            minLines = 3,
                            modifier = Modifier.fillMaxWidth().testTag("revision-message"),
                        )
                        MessageErreur(message)
                    }
                },
                confirmButton = {
                    TextButton(enabled = !envoi && RevisionsNotes.message(texte) != null, modifier = Modifier.testTag("revision-envoyer"), onClick = {
                        RevisionsNotes.message(texte)?.let { m ->
                            val corps = RevisionSaisie(eleveId, ev.evaluationId, m)
                            agir(RevisionsNotes.DEMANDEE) {
                                modele.cles.executer(RevisionsNotes.intentionDemander(corps), famille = RevisionsNotes.familleDemander(corps)) { k ->
                                    client.demanderRevision(corps, k)
                                }
                            }
                        }
                    }) { Text("Envoyer") }
                },
                dismissButton = { TextButton(enabled = !envoi, onClick = { cible = null }) { Text("Retour") } },
            )
        }
        retrait?.let { r ->
            AlertDialog(
                properties = DIALOGUE_SECURISE,
                onDismissRequest = { if (!envoi) retrait = null },
                title = { Text("Retirer la demande ?") },
                text = { Text("${r.evaluationTitre} : le professeur ne verra plus cette demande.") },
                confirmButton = {
                    TextButton(enabled = !envoi, modifier = Modifier.testTag("revision-confirmer-retrait"), onClick = {
                        agir(RevisionsNotes.RETIREE) {
                            modele.cles.executer(RevisionsNotes.intention("retirer", r.id)) { k -> client.retirerRevision(r.id, k) }
                        }
                    }) { Text("Retirer") }
                },
                dismissButton = { TextButton(enabled = !envoi, onClick = { retrait = null }) { Text("Retour") } },
            )
        }
    }
}
