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
import androidx.compose.material3.Button
import androidx.compose.material3.Card
import androidx.compose.material3.FilterChip
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedButton
import androidx.compose.material3.Switch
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
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.semantics.LiveRegionMode
import androidx.compose.ui.semantics.liveRegion
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.unit.dp
import fr.scolia.mobile.app.AppModele
import fr.scolia.mobile.app.ui.Chargeur
import fr.scolia.mobile.app.ui.DIALOGUE_SECURISE
import fr.scolia.mobile.app.ui.Ligne
import fr.scolia.mobile.app.ui.MessageErreur
import fr.scolia.mobile.app.ui.MiseAJour
import fr.scolia.mobile.app.ui.Titre
import fr.scolia.mobile.core.ErreurApi
import fr.scolia.mobile.core.Lecture
import fr.scolia.mobile.core.JournalRetenue
import fr.scolia.mobile.core.ListeRetenue
import fr.scolia.mobile.core.RetenuesAed
import fr.scolia.mobile.core.SeanceRetenue
import fr.scolia.mobile.core.clorePointageRetenue
import fr.scolia.mobile.core.listeRetenue
import fr.scolia.mobile.core.pointerRetenue
import fr.scolia.mobile.core.seancesRetenue
import kotlinx.coroutines.launch
import java.time.LocalDate

/** Déclaration de l'écran du module « Retenues » (une ligne dans [RegistreEcrans]). */
val ecranRetenuesAed = EcranDeclare(RetenuesAed.MODULE) { m, _, _ -> EcranRetenuesAed(m) }

private fun <T> directe(v: T): Lecture<T> = Lecture(v, false, System.currentTimeMillis())

/**
 * Discipline (socle 13, D11) : séances de retenue de la semaine, puis l'appel d'une séance (présent, en retard, absent,
 * excusé ; travail rendu), enregistré après confirmation, et clôture. La liste ne porte ni motif ni donneur. Le serveur juge
 * qui voit quelle séance. Lecture directe, aucune copie hors ligne.
 */
@Composable
fun EcranRetenuesAed(modele: AppModele) {
    var ouverte by remember { mutableStateOf<SeanceRetenue?>(null) }
    val s = ouverte
    if (s == null) {
        ListeSeances(modele) { ouverte = it }
    } else {
        AppelRetenue(modele, s) { ouverte = null }
    }
}

@Composable
private fun ListeSeances(modele: AppModele, ouvrir: (SeanceRetenue) -> Unit) {
    val client = modele.client!!
    Column(Modifier.verticalScroll(rememberScrollState()), verticalArrangement = Arrangement.spacedBy(8.dp)) {
        Titre("Retenues")
        modele.journalRetenue.seancesEnAttente().forEach { id -> PointagesEnAttente(modele, id) {} }
        Text("Les séances des ${RetenuesAed.JOURS} prochains jours. Ouvrez une séance pour faire l'appel.", style = MaterialTheme.typography.bodyMedium)
        Chargeur("retenues-seances", modele::sessionPerdue, {
            val du = LocalDate.now()
            directe(RetenuesAed.ordonner(client.seancesRetenue(du.toString(), du.plusDays(RetenuesAed.JOURS - 1).toString())))
        }) { l, recharger ->
            if (l.isEmpty()) Text("Aucune séance de retenue sur la période.")
            l.forEach { s ->
                Row(Modifier.fillMaxWidth(), verticalAlignment = Alignment.CenterVertically) {
                    Column(Modifier.weight(1f)) { Ligne(RetenuesAed.titre(s), RetenuesAed.detailSeance(s)) }
                    OutlinedButton(onClick = { ouvrir(s) }, modifier = Modifier.heightIn(min = 48.dp).testTag("retenue-ouvrir-${s.id}")) { Text("Ouvrir") }
                }
                HorizontalDivider()
            }
            TextButton(onClick = recharger, modifier = Modifier.heightIn(min = 48.dp)) { Text("Actualiser") }
        }
    }
}

private enum class Confirmation { POINTER, CLORE }

@Composable
private fun AppelRetenue(modele: AppModele, seance: SeanceRetenue, retour: () -> Unit) {
    val client = modele.client!!
    var version by remember { mutableIntStateOf(0) }
    val choix = remember { mutableStateMapOf<String, String>() }
    val travail = remember { mutableStateMapOf<String, Boolean>() }
    var confirmation by remember { mutableStateOf<Confirmation?>(null) }
    var envoi by remember { mutableStateOf(false) }
    var erreur by remember { mutableStateOf<String?>(null) }
    var info by remember { mutableStateOf<String?>(null) }
    val portee = rememberCoroutineScope()

    Column(Modifier.verticalScroll(rememberScrollState()), verticalArrangement = Arrangement.spacedBy(8.dp)) {
        Titre(RetenuesAed.titre(seance))
        TextButton(onClick = retour, modifier = Modifier.heightIn(min = 48.dp)) { Text("‹ Les séances") }
        info?.let { Card(Modifier.fillMaxWidth().semantics { liveRegion = LiveRegionMode.Polite }.testTag("retenue-info")) { Text(it, Modifier.padding(16.dp)) } }
        MessageErreur(erreur)
        PointagesEnAttente(modele, seance.id) { version++ }
        Text(RetenuesAed.INFO_ABSENCE, style = MaterialTheme.typography.bodySmall)
        Chargeur("retenue-liste-${seance.id}#$version", modele::sessionPerdue, { directe(client.listeRetenue(seance.id)) }) { l: ListeRetenue, _ ->
            val pointable = RetenuesAed.pointable(l.seance)
            if (l.lignes.isEmpty()) Text("Aucun élève affecté à cette séance.")
            l.lignes.forEach { ligne ->
                val deja = ligne.presence
                val actuel = choix[ligne.punitionId] ?: deja
                Column(Modifier.fillMaxWidth().padding(vertical = 4.dp), verticalArrangement = Arrangement.spacedBy(4.dp)) {
                    Ligne(
                        ligne.eleveNom + (ligne.classe?.let { " ($it)" } ?: ""),
                        listOfNotNull(ligne.travail?.takeIf { it.isNotBlank() }?.let { "Travail : $it" }, ligne.dureeMinutes?.let { "$it min" }, deja?.let { "Pointé : ${RetenuesAed.libellePresence(it)}" }).joinToString(" · "),
                    )
                    if (pointable && RetenuesAed.choisissable(ligne)) {
                        Row(horizontalArrangement = Arrangement.spacedBy(4.dp)) {
                            RetenuesAed.PRESENCES.forEach { p ->
                                FilterChip(
                                    selected = actuel == p,
                                    onClick = { choix[ligne.punitionId] = p },
                                    label = { Text(RetenuesAed.libellePresence(p)) },
                                    modifier = Modifier.heightIn(min = 48.dp).testTag("retenue-${ligne.punitionId}-$p"),
                                )
                            }
                        }
                        if (actuel == "present" || actuel == "retard") {
                            Row(verticalAlignment = Alignment.CenterVertically) {
                                Switch(
                                    checked = travail[ligne.punitionId] ?: ligne.travailRendu ?: false,
                                    onCheckedChange = { travail[ligne.punitionId] = it },
                                    modifier = Modifier.testTag("retenue-travail-${ligne.punitionId}"),
                                )
                                Text("Travail rendu", Modifier.padding(start = 8.dp))
                            }
                        }
                    }
                }
                HorizontalDivider()
            }
            if (pointable) {
                val restants = RetenuesAed.restants(l, choix).size
                if (restants > 0) Text("$restants élève(s) sans pointage.", style = MaterialTheme.typography.bodySmall)
                Button(
                    enabled = !envoi && RetenuesAed.corps(choix, travail) != null,
                    onClick = { erreur = null; confirmation = Confirmation.POINTER },
                    modifier = Modifier.fillMaxWidth().heightIn(min = 48.dp).testTag("retenue-enregistrer"),
                ) { Text("Enregistrer l'appel") }
                if (!RetenuesAed.peutClore(l)) Text(RetenuesAed.INFO_CLORE, style = MaterialTheme.typography.bodySmall)
                OutlinedButton(
                    enabled = !envoi && RetenuesAed.peutClore(l),
                    onClick = { erreur = null; confirmation = Confirmation.CLORE },
                    modifier = Modifier.fillMaxWidth().heightIn(min = 48.dp).testTag("retenue-clore"),
                ) { Text("Clore la séance") }
            } else {
                Text("Séance ${RetenuesAed.libelleEtat(l.seance.etat).lowercase()} : l'appel n'est plus modifiable ici.")
            }
        }
    }

    confirmation?.let { c ->
        val corps = RetenuesAed.corps(choix, travail)
        AlertDialog(
            properties = DIALOGUE_SECURISE,
            onDismissRequest = { if (!envoi) confirmation = null },
            title = { Text(if (c == Confirmation.POINTER) RetenuesAed.questionPointer(corps?.lignes?.size ?: 0) else RetenuesAed.QUESTION_CLORE) },
            confirmButton = {
                TextButton(
                    enabled = !envoi && (c == Confirmation.CLORE || corps != null),
                    modifier = Modifier.testTag("retenue-confirmer"),
                    onClick = {
                        envoi = true
                        portee.launch {
                            erreur = null
                            try {
                                if (c == Confirmation.POINTER && corps != null) {
                                    // Des pointages attendent : les nouveaux les rejoignent et tout part après relecture.
                                    if (modele.journalRetenue.enAttente(seance.id).isNotEmpty()) throw ErreurApi.HorsLigne(null)
                                    modele.cles.executer(RetenuesAed.intentionPointer(seance.id, corps), "retenue-${seance.id}") { k -> client.pointerRetenue(seance.id, corps, k) }
                                    choix.clear()
                                    travail.clear()
                                    info = "Appel enregistré."
                                } else {
                                    modele.cles.executer(RetenuesAed.intentionClore(seance.id), "retenue-${seance.id}") { k -> client.clorePointageRetenue(seance.id, k) }
                                    info = "Séance close."
                                }
                                version++
                            } catch (x: ErreurApi.NonAuthentifie) {
                                modele.sessionPerdue()
                            } catch (x: ErreurApi.AppliTropAncienne) {
                                MiseAJour.exiger(x.message)
                            } catch (x: kotlinx.coroutines.CancellationException) {
                                throw x
                            } catch (x: ErreurApi.HorsLigne) {
                                if (c == Confirmation.POINTER && corps != null) {
                                    modele.journalRetenue.noter(seance.id, corps)
                                    modele.enregistrerJournalRetenue()
                                    choix.clear()
                                    travail.clear()
                                    info = JournalRetenue.GARDE
                                } else {
                                    erreur = RetenuesAed.MESSAGE_COUPURE
                                }
                                version++
                            } catch (x: Exception) {
                                // Refus du serveur (séance déjà tenue, élève hors séance…) : message tel quel, état relu.
                                erreur = x.message
                                version++
                            } finally {
                                envoi = false
                                confirmation = null
                            }
                        }
                    },
                ) { Text(if (c == Confirmation.POINTER) "Enregistrer" else "Clore") }
            },
            dismissButton = { TextButton(enabled = !envoi, onClick = { confirmation = null }) { Text("Annuler") } },
        )
    }
}

/** Pointages gardés sur le téléphone pour une séance, avec leur envoi. */
@Composable
private fun PointagesEnAttente(modele: AppModele, seanceId: String, envoye: () -> Unit) {
    var n by remember(seanceId) { mutableIntStateOf(modele.journalRetenue.enAttente(seanceId).size) }
    var message by remember(seanceId) { mutableStateOf<String?>(null) }
    var envoi by remember { mutableStateOf(false) }
    val portee = rememberCoroutineScope()
    // Relu à chaque recomposition : le journal n'est pas un état Compose.
    n = modele.journalRetenue.enAttente(seanceId).size
    message?.let { Text(it, style = MaterialTheme.typography.bodySmall, modifier = Modifier.testTag("retenue-envoi")) }
    if (n == 0) return
    Text(JournalRetenue.libelleEnAttente(n), color = MaterialTheme.colorScheme.error)
    OutlinedButton(
        enabled = !envoi,
        modifier = Modifier.heightIn(min = 48.dp).testTag("retenue-envoyer-$seanceId"),
        onClick = {
            envoi = true
            portee.launch {
                val client = modele.client!!
                try {
                    val bilan = modele.journalRetenue.envoyer(seanceId, { client.listeRetenue(it) }) { id, b ->
                        modele.cles.executer(RetenuesAed.intentionPointer(id, b), "retenue-$id") { k -> client.pointerRetenue(id, b, k) }
                    }
                    message = JournalRetenue.libelleBilan(bilan)
                    n = modele.journalRetenue.enAttente(seanceId).size
                    envoye()
                } catch (x: ErreurApi.NonAuthentifie) {
                    modele.sessionPerdue()
                } catch (x: ErreurApi.AppliTropAncienne) {
                    MiseAJour.exiger(x.message)
                } catch (x: kotlinx.coroutines.CancellationException) {
                    throw x
                } catch (x: Exception) {
                    message = x.message
                } finally {
                    modele.enregistrerJournalRetenue()
                    envoi = false
                }
            }
        },
    ) { Text("Envoyer maintenant") }
}
