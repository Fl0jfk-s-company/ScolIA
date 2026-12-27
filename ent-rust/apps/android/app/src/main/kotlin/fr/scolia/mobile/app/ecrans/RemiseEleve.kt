package fr.scolia.mobile.app.ecrans

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.selection.selectable
import androidx.compose.foundation.selection.selectableGroup
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.Button
import androidx.compose.material3.Card
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedButton
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.RadioButton
import androidx.compose.material3.Switch
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableLongStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.semantics.LiveRegionMode
import androidx.compose.ui.semantics.Role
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
import fr.scolia.mobile.core.EleveLigne
import fr.scolia.mobile.core.EleveListe
import fr.scolia.mobile.core.FicheEleve
import fr.scolia.mobile.core.Lecture
import fr.scolia.mobile.core.PersonneRemise
import fr.scolia.mobile.core.RemiseEleve
import fr.scolia.mobile.core.listerEleves
import fr.scolia.mobile.core.personnesPourRemise
import fr.scolia.mobile.core.remettreEleve
import kotlinx.coroutines.launch

/** Déclaration de l'écran du module « Remise d'un élève » (une ligne dans [RegistreEcrans]). */
val ecranRemiseEleve = EcranDeclare(RemiseEleve.MODULE) { m, _, _ -> EcranRemiseEleve(m) }

private fun <T> directe(v: T): Lecture<T> = Lecture(v, false, System.currentTimeMillis())

/**
 * Accueil, remise d'un élève à une personne (socle 14, AC2) : choisir l'élève, voir qui peut le prendre aujourd'hui (le serveur
 * applique la règle du socle 4 ; les interdictions s'affichent sans motif), choisir la personne et le motif, confirmer que la
 * pièce d'identité a été vue. Un refus du serveur s'affiche tel quel. Lecture directe, aucune copie hors ligne.
 */
@Composable
fun EcranRemiseEleve(modele: AppModele) {
    var eleve by remember { mutableStateOf<EleveLigne?>(null) }
    var info by remember { mutableStateOf<String?>(null) }
    var carte by remember { mutableStateOf(false) }
    if (carte) {
        EcranCarteRetrait(modele) { carte = false }
        return
    }
    val actuel = eleve
    if (actuel != null) {
        RemiseUnEleve(modele, actuel, fermer = { eleve = null }, fait = { info = it; eleve = null })
        return
    }
    val client = modele.client!!
    var saisie by remember { mutableStateOf("") }
    var terme by remember { mutableStateOf("") }
    var decalage by remember { mutableLongStateOf(0L) }
    Column(Modifier.verticalScroll(rememberScrollState()), verticalArrangement = Arrangement.spacedBy(8.dp)) {
        Titre("Remise d'un élève")
        info?.let {
            Card(Modifier.fillMaxWidth().semantics { liveRegion = LiveRegionMode.Polite }.testTag("remise-info")) { Text(it, Modifier.padding(16.dp)) }
        }
        OutlinedButton(onClick = { info = null; carte = true }, modifier = Modifier.fillMaxWidth().heightIn(min = 48.dp).testTag("remise-carte")) { Text("Vérifier une carte de retrait") }
        Text("Cherchez l'élève : le serveur vous dit qui peut le prendre aujourd'hui.", style = MaterialTheme.typography.bodyMedium)
        OutlinedTextField(
            saisie, { saisie = it },
            label = { Text("Nom ou prénom") },
            singleLine = true,
            isError = !FicheEleve.termeRecevable(saisie),
            supportingText = { if (!FicheEleve.termeRecevable(saisie)) Text("Au moins deux caractères.") },
            modifier = Modifier.fillMaxWidth().testTag("remise-recherche"),
        )
        Button(
            onClick = { if (FicheEleve.termeRecevable(saisie)) { terme = saisie.trim(); decalage = 0 } },
            modifier = Modifier.fillMaxWidth().heightIn(min = 48.dp).testTag("remise-chercher"),
        ) { Text("Rechercher") }
        Chargeur("remise-eleves|$terme|$decalage", modele::sessionPerdue, {
            directe(
                try {
                    client.listerEleves(terme, decalage)
                } catch (e: ErreurApi.Interdit) {
                    EleveListe()
                },
            )
        }) { l, _ ->
            Text(FicheEleve.resume(l), style = MaterialTheme.typography.bodyMedium)
            l.eleves.forEach { e ->
                Ligne(FicheEleve.nomComplet(e), e.classe)
                OutlinedButton(onClick = { info = null; eleve = e }, modifier = Modifier.heightIn(min = 48.dp).testTag("remise-eleve-${e.id}")) { Text("Remettre cet élève") }
                HorizontalDivider()
            }
            Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                if (l.decalage > 0) OutlinedButton(onClick = { decalage = maxOf(0L, decalage - FicheEleve.PAGE) }, modifier = Modifier.heightIn(min = 48.dp)) { Text("Précédents") }
                if (FicheEleve.encore(l)) OutlinedButton(onClick = { decalage += FicheEleve.PAGE }, modifier = Modifier.heightIn(min = 48.dp)) { Text("Suivants") }
            }
        }
    }
}

@Composable
private fun RemiseUnEleve(modele: AppModele, eleve: EleveLigne, fermer: () -> Unit, fait: (String) -> Unit) {
    val client = modele.client!!
    val nomEleve = FicheEleve.nomComplet(eleve)
    // Choix en mémoire seulement (jamais dans l'état d'instance sauvegardé).
    var choisie by remember { mutableStateOf<PersonneRemise?>(null) }
    var motif by remember { mutableStateOf(RemiseEleve.MOTIFS.first()) }
    var pieceVue by remember { mutableStateOf(false) }
    var tente by remember { mutableStateOf(false) }
    var confirmer by remember { mutableStateOf(false) }
    var envoi by remember { mutableStateOf(false) }
    var erreur by remember { mutableStateOf<String?>(null) }
    val portee = rememberCoroutineScope()

    Column(Modifier.verticalScroll(rememberScrollState()), verticalArrangement = Arrangement.spacedBy(8.dp)) {
        Titre(nomEleve)
        MessageErreur(erreur)
        Chargeur("remise-${eleve.id}", modele::sessionPerdue, {
            directe(
                try {
                    client.personnesPourRemise(eleve.id)
                } catch (e: ErreurApi.Interdit) {
                    null
                } catch (e: ErreurApi.Introuvable) {
                    null
                },
            )
        }) { p, _ ->
            // 403 et 404 : même message, sans dire si l'élève existe ni pourquoi il est caché.
            if (p == null) {
                Text("Information non disponible.")
            } else {
                RemiseEleve.messageBlocage(p)?.let {
                    Card(Modifier.fillMaxWidth().testTag("remise-blocage")) { Text(it, Modifier.padding(16.dp), style = MaterialTheme.typography.titleSmall) }
                }
                if (p.interdites.isNotEmpty()) {
                    Titre("Ne pas remettre à")
                    p.interdites.forEach { Ligne(RemiseEleve.nomComplet(it), "Prévenir la direction") }
                }
                if (RemiseEleve.remisePossible(p)) {
                    Titre("Peut prendre l'élève aujourd'hui")
                    Column(Modifier.selectableGroup()) {
                        p.autorisees.forEach { a ->
                            Row(
                                Modifier.fillMaxWidth().heightIn(min = 48.dp).selectable(selected = choisie == a, role = Role.RadioButton, onClick = { choisie = a }).testTag("remise-personne-${a.personneId}"),
                                verticalAlignment = Alignment.CenterVertically,
                            ) {
                                RadioButton(selected = choisie == a, onClick = null)
                                Column(Modifier.padding(start = 8.dp)) {
                                    Text(RemiseEleve.nomComplet(a))
                                    if (RemiseEleve.detailPersonne(a).isNotEmpty()) Text(RemiseEleve.detailPersonne(a), style = MaterialTheme.typography.bodySmall)
                                }
                            }
                        }
                    }
                    Titre("Motif")
                    Column(Modifier.selectableGroup()) {
                        RemiseEleve.MOTIFS.forEach { m ->
                            Row(
                                Modifier.fillMaxWidth().heightIn(min = 48.dp).selectable(selected = motif == m, role = Role.RadioButton, onClick = { motif = m }),
                                verticalAlignment = Alignment.CenterVertically,
                            ) {
                                RadioButton(selected = motif == m, onClick = null)
                                Text(RemiseEleve.libelleMotif(m), Modifier.padding(start = 8.dp))
                            }
                        }
                    }
                    Row(verticalAlignment = Alignment.CenterVertically) {
                        Switch(checked = pieceVue, onCheckedChange = { pieceVue = it }, modifier = Modifier.testTag("remise-piece"))
                        Text("Pièce d'identité vue", Modifier.padding(start = 8.dp))
                    }
                    Text(RemiseEleve.MESSAGE_PIECE, style = MaterialTheme.typography.bodySmall)
                    if (tente && choisie == null) Text("Choisissez la personne.", color = MaterialTheme.colorScheme.error)
                    if (tente && !pieceVue) Text("Indiquez que la pièce d'identité a été vue.", color = MaterialTheme.colorScheme.error)
                    Button(
                        onClick = {
                            tente = true
                            erreur = null
                            if (RemiseEleve.corps(eleve.id, choisie?.personneId, motif, pieceVue) != null) confirmer = true
                        },
                        modifier = Modifier.fillMaxWidth().heightIn(min = 56.dp).testTag("remise-remettre"),
                    ) { Text("Remettre l'élève") }
                }
            }
        }
        OutlinedButton(onClick = fermer, enabled = !envoi, modifier = Modifier.fillMaxWidth().heightIn(min = 48.dp)) { Text("Autre élève") }
    }

    val personne = choisie
    val corps = RemiseEleve.corps(eleve.id, personne?.personneId, motif, pieceVue)
    if (confirmer && personne != null && corps != null) {
        AlertDialog(
            properties = DIALOGUE_SECURISE,
            onDismissRequest = { if (!envoi) confirmer = false },
            title = { Text(RemiseEleve.questionRemise(nomEleve, personne, motif)) },
            text = { Text("La remise est enregistrée avec votre nom et l'heure du serveur. Une remise hors fin de journée est une sortie anticipée : l'appel du jour la voit et les responsables sont prévenus.") },
            confirmButton = {
                TextButton(
                    enabled = !envoi,
                    modifier = Modifier.testTag("remise-confirmer"),
                    onClick = {
                        envoi = true
                        portee.launch {
                            erreur = null
                            try {
                                modele.cles.executer(RemiseEleve.intention(corps)) { k -> client.remettreEleve(corps, k) }
                                fait(RemiseEleve.infoRemise(nomEleve, personne, motif))
                            } catch (e: ErreurApi.NonAuthentifie) {
                                modele.sessionPerdue()
                            } catch (e: ErreurApi.AppliTropAncienne) {
                                MiseAJour.exiger(e.message)
                            } catch (e: kotlinx.coroutines.CancellationException) {
                                throw e
                            } catch (e: ErreurApi.HorsLigne) {
                                erreur = RemiseEleve.MESSAGE_COUPURE
                            } catch (e: Exception) {
                                // Refus tracé par le serveur (« ne pas remettre l'élève à cette personne… ») : message tel quel.
                                erreur = e.message
                            } finally {
                                envoi = false
                                confirmer = false
                            }
                        }
                    },
                ) { Text("Remettre") }
            },
            dismissButton = { TextButton(enabled = !envoi, onClick = { confirmer = false }) { Text("Annuler") } },
        )
    }
}
