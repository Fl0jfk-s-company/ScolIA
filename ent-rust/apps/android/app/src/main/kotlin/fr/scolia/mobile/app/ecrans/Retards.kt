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
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.Button
import androidx.compose.material3.Card
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedButton
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.RadioButton
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.saveable.rememberSaveable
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
import fr.scolia.mobile.core.FicheEleve
import fr.scolia.mobile.core.Lecture
import fr.scolia.mobile.core.RetardMobile
import fr.scolia.mobile.core.Retards
import fr.scolia.mobile.core.RetardsModule
import fr.scolia.mobile.core.enregistrerBilletEntree
import fr.scolia.mobile.core.listerEleves
import fr.scolia.mobile.core.retardsDuJour
import kotlinx.coroutines.launch

/** Déclaration de l'écran du module « Retards » (une ligne dans [RegistreEcrans]). */
val ecranRetards = EcranDeclare(RetardsModule.RETARDS) { m, _, _ -> EcranRetards(m) }

/**
 * Retards et billets d'entrée (socle 12, AS7a) : l'élève arrive en retard, la vie scolaire le choisit, note l'heure
 * et le motif ; le serveur numérote le billet et corrige l'appel. Envoi après confirmation. Retards collectifs,
 * annulation et retards répétés : sur le web.
 */
@Composable
fun EcranRetards(modele: AppModele) {
    val client = modele.client!!
    var recherche by rememberSaveable { mutableStateOf("") }
    var trouves by remember { mutableStateOf<List<EleveLigne>>(emptyList()) }
    var eleve by remember { mutableStateOf<EleveLigne?>(null) }
    var heure by rememberSaveable { mutableStateOf("") }
    var minutes by rememberSaveable { mutableStateOf("") }
    var motif by rememberSaveable { mutableStateOf("") }
    var tente by remember { mutableStateOf(false) }
    var confirmer by remember { mutableStateOf(false) }
    var envoi by remember { mutableStateOf(false) }
    var cherche by remember { mutableStateOf(false) }
    var erreur by remember { mutableStateOf<String?>(null) }
    var recu by remember { mutableStateOf<RetardMobile?>(null) }
    var version by remember { mutableIntStateOf(0) }
    val portee = rememberCoroutineScope()

    fun chercher() {
        if (!FicheEleve.termeRecevable(recherche) || recherche.isBlank()) {
            erreur = "Saisissez au moins 2 caractères du nom ou du prénom."
            return
        }
        cherche = true
        erreur = null
        portee.launch {
            try {
                trouves = client.listerEleves(recherche).eleves
                if (trouves.isEmpty()) erreur = "Aucun élève ne correspond."
            } catch (e: ErreurApi.NonAuthentifie) {
                modele.sessionPerdue()
            } catch (e: ErreurApi.AppliTropAncienne) {
                MiseAJour.exiger(e.message)
            } catch (e: kotlinx.coroutines.CancellationException) {
                throw e
            } catch (e: Exception) {
                erreur = e.message
            } finally {
                cherche = false
            }
        }
    }

    val erreurHeure = Retards.erreurHeure(heure)
    val erreurMinutes = Retards.erreurMinutes(minutes)

    Column(Modifier.verticalScroll(rememberScrollState()), verticalArrangement = Arrangement.spacedBy(8.dp)) {
        Titre("Retards")
        Text("Un élève arrive en retard : choisissez-le, indiquez l'heure d'arrivée et le motif. Le billet d'entrée est numéroté et l'appel corrigé.")
        recu?.let { r ->
            Card(Modifier.fillMaxWidth().semantics { liveRegion = LiveRegionMode.Polite }.testTag("retards-recu")) {
                Column(Modifier.padding(16.dp), verticalArrangement = Arrangement.spacedBy(4.dp)) {
                    Text(Retards.confirmation(r), style = MaterialTheme.typography.titleMedium)
                    if (r.lignesCorrigees > 0) Text("${r.lignesCorrigees} séance(s) corrigée(s) : absent devient en retard.")
                }
            }
        }
        val choisi = eleve
        if (choisi == null) {
            OutlinedTextField(
                recherche, { recherche = it },
                label = { Text("Rechercher un élève (nom, prénom)") },
                singleLine = true,
                keyboardOptions = KeyboardOptions(),
                modifier = Modifier.fillMaxWidth().testTag("retards-recherche"),
            )
            OutlinedButton(
                onClick = { chercher() },
                enabled = !cherche && recherche.isNotBlank(),
                modifier = Modifier.fillMaxWidth().heightIn(min = 48.dp).testTag("retards-chercher"),
            ) { Text("Chercher") }
            MessageErreur(erreur)
            trouves.forEach { e ->
                TextButton(
                    onClick = { eleve = e; recu = null; erreur = null },
                    modifier = Modifier.fillMaxWidth().heightIn(min = 48.dp),
                ) { Text("${FicheEleve.nomComplet(e)}${e.classe?.let { " · $it" } ?: ""}") }
            }
        } else {
            Text("Élève : ${FicheEleve.nomComplet(choisi)}", style = MaterialTheme.typography.titleMedium, modifier = Modifier.testTag("retards-eleve"))
            OutlinedTextField(
                heure, { heure = it.take(6) },
                label = { Text("Heure d'arrivée") },
                supportingText = { Text(if (tente && erreurHeure != null) erreurHeure else "Exemple : 08:20") },
                isError = tente && erreurHeure != null,
                singleLine = true,
                modifier = Modifier.fillMaxWidth().testTag("retards-heure"),
            )
            Text("Motif", style = MaterialTheme.typography.titleSmall)
            Column(Modifier.selectableGroup()) {
                Retards.MOTIFS.forEach { v ->
                    Row(
                        Modifier.fillMaxWidth().heightIn(min = 48.dp).selectable(selected = v == motif, role = Role.RadioButton, onClick = { motif = v }),
                        verticalAlignment = Alignment.CenterVertically,
                    ) {
                        RadioButton(selected = v == motif, onClick = null)
                        Text(Retards.libelleMotif(v), Modifier.padding(start = 8.dp))
                    }
                }
            }
            OutlinedTextField(
                minutes, { minutes = it.take(4) },
                label = { Text("Minutes de retard (facultatif)") },
                supportingText = { Text(if (erreurMinutes != null) erreurMinutes else "À remplir seulement si l'élève n'avait aucun cours en cours.") },
                isError = erreurMinutes != null,
                singleLine = true,
                modifier = Modifier.fillMaxWidth().testTag("retards-minutes"),
            )
            MessageErreur(erreur)
            Button(
                onClick = {
                    tente = true
                    if (motif.isEmpty()) erreur = "Choisissez le motif."
                    else if (erreurHeure == null && erreurMinutes == null) { erreur = null; confirmer = true }
                },
                enabled = !envoi,
                modifier = Modifier.fillMaxWidth().heightIn(min = 48.dp).testTag("retards-enregistrer"),
            ) { Text("Enregistrer le billet d'entrée") }
            TextButton(onClick = { eleve = null; erreur = null; tente = false }, modifier = Modifier.heightIn(min = 48.dp)) {
                Text("Changer d'élève")
            }
        }

        val aConfirmer = eleve
        if (confirmer && aConfirmer != null) {
            AlertDialog(
                properties = DIALOGUE_SECURISE,
                onDismissRequest = { if (!envoi) confirmer = false },
                title = { Text("Enregistrer ce retard ?") },
                text = { Text("${FicheEleve.nomComplet(aConfirmer)} arrive à ${heure.trim()} (${Retards.libelleMotif(motif).lowercase()}). La famille en sera informée.") },
                confirmButton = {
                    TextButton(
                        enabled = !envoi,
                        modifier = Modifier.testTag("retards-confirmer"),
                        onClick = {
                            envoi = true
                            portee.launch {
                                erreur = null
                                try {
                                    recu = client.enregistrerBilletEntree(Retards.corps(aConfirmer.id, heure, motif, minutes))
                                    eleve = null
                                    heure = ""
                                    minutes = ""
                                    tente = false
                                    version++
                                } catch (e: ErreurApi.NonAuthentifie) {
                                    modele.sessionPerdue()
                                } catch (e: ErreurApi.AppliTropAncienne) {
                                    MiseAJour.exiger(e.message)
                                } catch (e: kotlinx.coroutines.CancellationException) {
                                    throw e
                                } catch (e: ErreurApi.HorsLigne) {
                                    erreur = Retards.MESSAGE_COUPURE
                                } catch (e: Exception) {
                                    erreur = e.message
                                } finally {
                                    envoi = false
                                    confirmer = false
                                }
                            }
                        },
                    ) { Text("Enregistrer") }
                },
                dismissButton = { TextButton(enabled = !envoi, onClick = { confirmer = false }) { Text("Annuler") } },
            )
        }

        HorizontalDivider(Modifier.padding(vertical = 8.dp))
        Titre("Retards du jour")
        Chargeur(version, modele::sessionPerdue, { Lecture(client.retardsDuJour(), false, System.currentTimeMillis()) }) { liste, _ ->
            if (liste.isEmpty()) Text("Aucun retard enregistré aujourd'hui.")
            liste.forEach { r ->
                Ligne(r.eleveNom.ifEmpty { "Élève" }, Retards.resume(r) + if (r.annule) " · annulé" else "")
                HorizontalDivider()
            }
        }
    }
}
