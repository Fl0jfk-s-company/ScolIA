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
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.semantics.heading
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.unit.dp
import fr.scolia.mobile.app.AppModele
import fr.scolia.mobile.app.ui.Chargeur
import fr.scolia.mobile.app.ui.DIALOGUE_SECURISE
import fr.scolia.mobile.app.ui.MessageErreur
import fr.scolia.mobile.app.ui.MiseAJour
import fr.scolia.mobile.app.ui.Titre
import fr.scolia.mobile.core.AbsenceOrganisation
import fr.scolia.mobile.core.AbsencePersonnel
import fr.scolia.mobile.core.AbsencesPersonnel
import fr.scolia.mobile.core.ErreurApi
import fr.scolia.mobile.core.Lecture
import kotlinx.coroutines.launch
import fr.scolia.mobile.core.absencesAValider
import fr.scolia.mobile.core.absencesEquipe
import fr.scolia.mobile.core.refuserAbsence
import fr.scolia.mobile.core.validerAbsence

/** Déclaration de l'écran « Absences de l'équipe » (une ligne dans [RegistreEcrans]). */
val ecranAbsencesEquipe = EcranDeclare(fr.scolia.mobile.core.AbsencesPersonnel.MODULE_EQUIPE) { m, _, _ -> EcranAbsencesEquipe(m) }

/** Décision du valideur, en attente de sa confirmation. */
private sealed interface Decision {
    val absence: AbsencePersonnel
    data class Valider(override val absence: AbsencePersonnel) : Decision
    data class Refuser(override val absence: AbsencePersonnel) : Decision
}

/**
 * Absences de l'équipe (socle 15, lot A12) : la direction, les valideurs et la vie scolaire voient qui est absent un
 * jour donné (sans nature ni motif : R-AP3) et le valideur décide (valider, refuser) depuis son téléphone. Requalifier,
 * instruire, pièces justificatives, remplacement et compteurs restent sur le web (D-003). Le serveur filtre et décide :
 * une section que le compte n'a pas le droit de lire (403) est simplement absente.
 */
@Composable
fun EcranAbsencesEquipe(modele: AppModele) {
    val client = modele.client!!
    val portee = rememberCoroutineScope()
    var jour by remember { mutableStateOf(AbsencesPersonnel.aujourdhui()) }
    var version by remember { mutableIntStateOf(0) }
    var decision by remember { mutableStateOf<Decision?>(null) }
    var note by remember { mutableStateOf("") }
    var envoi by remember { mutableStateOf(false) }
    var erreur by remember { mutableStateOf<String?>(null) }

    Column(Modifier.verticalScroll(rememberScrollState()), verticalArrangement = Arrangement.spacedBy(8.dp)) {
        Titre("Absences de l'équipe")
        Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
            OutlinedButton({ AbsencesPersonnel.jourDecale(jour, -1)?.let { jour = it } }, Modifier.heightIn(min = 48.dp).testTag("equipe-veille")) { Text("Veille") }
            OutlinedButton({ jour = AbsencesPersonnel.aujourdhui() }, Modifier.heightIn(min = 48.dp)) { Text("Aujourd'hui") }
            OutlinedButton({ AbsencesPersonnel.jourDecale(jour, 1)?.let { jour = it } }, Modifier.heightIn(min = 48.dp).testTag("equipe-lendemain")) { Text("Lendemain") }
        }
        Text(AbsencesPersonnel.jourLisible(jour), style = MaterialTheme.typography.titleMedium, modifier = Modifier.semantics { heading() })

        Chargeur(
            jour, modele::sessionPerdue,
            {
                try {
                    Lecture<List<AbsenceOrganisation>?>(client.absencesEquipe(jour, jour), false, System.currentTimeMillis())
                } catch (e: ErreurApi.Interdit) {
                    Lecture<List<AbsenceOrganisation>?>(null, false, System.currentTimeMillis()) // pas de droit de lecture : section absente
                }
            },
        ) { liste, _ ->
            if (liste != null) {
                Text("Qui est absent", style = MaterialTheme.typography.titleSmall)
                if (liste.isEmpty()) Text("Personne n'est signalé absent ce jour-là.")
                liste.forEach { a ->
                    Text(AbsencesPersonnel.ligneEquipe(a), Modifier.heightIn(min = 48.dp).padding(vertical = 4.dp).testTag("equipe-${a.id}"))
                    HorizontalDivider()
                }
            }
        }

        HorizontalDivider(Modifier.padding(vertical = 8.dp))
        MessageErreur(erreur)
        Chargeur(
            version, modele::sessionPerdue,
            {
                try {
                    Lecture<List<AbsencePersonnel>?>(client.absencesAValider(), false, System.currentTimeMillis())
                } catch (e: ErreurApi.Interdit) {
                    Lecture<List<AbsencePersonnel>?>(null, false, System.currentTimeMillis()) // pas valideur : section absente
                }
            },
        ) { file, _ ->
            if (file != null) {
                Text("À valider", style = MaterialTheme.typography.titleSmall)
                if (file.isEmpty()) Text("Aucune absence en attente de décision.")
                file.forEach { a ->
                    Card(Modifier.fillMaxWidth().testTag("avalider-${a.id}")) {
                        Column(Modifier.padding(12.dp), verticalArrangement = Arrangement.spacedBy(4.dp)) {
                            Text(a.agentLabel?.takeIf { it.isNotBlank() } ?: "Un agent", style = MaterialTheme.typography.titleMedium)
                            Text(AbsencesPersonnel.periode(a))
                            Text(listOfNotNull(a.natureLibelle, AbsencesPersonnel.libelleEtat(a.etat)).joinToString(" · "), style = MaterialTheme.typography.bodySmall)
                            if (a.decision == "externe") {
                                Text("L'employeur décide : l'établissement prend en compte.", style = MaterialTheme.typography.bodySmall)
                            }
                        }
                        if (AbsencesPersonnel.peutDecider(a)) {
                            Row(Modifier.padding(horizontal = 8.dp), horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                                OutlinedButton({ decision = Decision.Valider(a); erreur = null }, Modifier.heightIn(min = 48.dp).testTag("valider-${a.id}")) { Text("Valider") }
                                if (a.decision != "externe") {
                                    OutlinedButton({ note = ""; decision = Decision.Refuser(a); erreur = null }, Modifier.heightIn(min = 48.dp)) { Text("Refuser") }
                                }
                            }
                        }
                    }
                }
            }
        }

        decision?.let { d ->
            val erreurNote = AbsencesPersonnel.erreurNote(note)
            AlertDialog(
                properties = DIALOGUE_SECURISE,
                onDismissRequest = { if (!envoi) decision = null },
                title = { Text(if (d is Decision.Valider) "Valider cette absence ?" else "Refuser cette absence ?") },
                text = {
                    Column(verticalArrangement = Arrangement.spacedBy(8.dp)) {
                        Text("${d.absence.agentLabel ?: "Un agent"} · ${AbsencesPersonnel.periode(d.absence)}")
                        Text(
                            if (d is Decision.Valider) "L'agent et ceux qui organisent la journée en sont informés."
                            else "L'agent en est informé. Le refus est impossible pour certaines natures : le serveur vous le dira.",
                        )
                        if (d is Decision.Refuser) {
                            OutlinedTextField(
                                note, { note = it.take(AbsencesPersonnel.NOTE_MAX + 20) },
                                label = { Text("Note pour les instructeurs (facultatif)") }, minLines = 2,
                                isError = erreurNote != null,
                                supportingText = { if (erreurNote != null) Text(erreurNote) },
                                modifier = Modifier.fillMaxWidth(),
                            )
                        }
                    }
                },
                confirmButton = {
                    TextButton(
                        enabled = !envoi && erreurNote == null,
                        modifier = Modifier.testTag("decision-ok"),
                        onClick = {
                            envoi = true
                            portee.launch {
                                val id = d.absence.id
                                try {
                                    if (d is Decision.Valider) {
                                        modele.cles.executer(AbsencesPersonnel.intentionDecision("valider", id)) { k -> client.validerAbsence(id, k) }
                                    } else {
                                        val n = AbsencesPersonnel.noteOuNull(note)
                                        modele.cles.executer(AbsencesPersonnel.intentionDecision("refuser", id, n)) { k -> client.refuserAbsence(id, n, k) }
                                    }
                                    decision = null
                                    version++
                                } catch (e: ErreurApi.NonAuthentifie) {
                                    modele.sessionPerdue()
                                } catch (e: ErreurApi.AppliTropAncienne) {
                                    MiseAJour.exiger(e.message)
                                } catch (e: kotlinx.coroutines.CancellationException) {
                                    throw e
                                } catch (e: ErreurApi.HorsLigne) {
                                    erreur = "La connexion a échoué : la décision n'est peut-être pas partie. Rouvrez la liste avant de recommencer."
                                    decision = null
                                } catch (e: Exception) {
                                    erreur = e.message ?: "Décision impossible."
                                    decision = null
                                } finally {
                                    envoi = false
                                }
                            }
                        },
                    ) { Text(if (d is Decision.Valider) "Valider" else "Refuser") }
                },
                dismissButton = { TextButton(enabled = !envoi, onClick = { decision = null }) { Text("Fermer") } },
            )
        }
    }
}
