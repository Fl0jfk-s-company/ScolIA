package fr.scolia.mobile.app.ecrans

import androidx.compose.foundation.clickable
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
import androidx.compose.material3.Checkbox
import androidx.compose.material3.FilterChip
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
import fr.scolia.mobile.app.ui.MessageErreur
import fr.scolia.mobile.app.ui.MiseAJour
import fr.scolia.mobile.app.ui.Titre
import fr.scolia.mobile.core.AccidentEleve
import fr.scolia.mobile.core.EleveCherche
import fr.scolia.mobile.core.ErreurApi
import fr.scolia.mobile.core.Lecture
import fr.scolia.mobile.core.SaisieAccident
import fr.scolia.mobile.core.chercherEleves
import fr.scolia.mobile.core.declarerAccident
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.launch
import java.time.Instant

// Socle 34 : déclarer un accident d'élève sur le vif. Rien n'est gardé sur le téléphone.

val ecranAccidentEleve = EcranDeclare(AccidentEleve.MODULE) { m, _, _ -> EcranAccidentEleve(m) }

@Composable
fun EcranAccidentEleve(modele: AppModele) {
    var eleve by remember { mutableStateOf<EleveCherche?>(null) }
    var saisie by remember { mutableStateOf("") }
    var terme by remember { mutableStateOf("") }
    var jour by remember { mutableStateOf(AccidentEleve.jour(Instant.now())) }
    var heure by remember { mutableStateOf(AccidentEleve.heure(Instant.now())) }
    var lieu by remember { mutableStateOf("") }
    var circonstances by remember { mutableStateOf("") }
    var soins by remember { mutableStateOf(emptySet<String>()) }
    var temoins by remember { mutableStateOf("") }
    var suite by remember { mutableStateOf("a_preciser") }
    var complement by remember { mutableStateOf("") }
    var erreur by remember { mutableStateOf<String?>(null) }
    var envoye by remember { mutableStateOf(false) }
    var dejaRecue by remember { mutableStateOf(false) }
    var confirmer by remember { mutableStateOf(false) }
    var envoi by remember { mutableStateOf(false) }
    val portee = rememberCoroutineScope()

    fun vider() {
        eleve = null; saisie = ""; terme = ""; lieu = ""; circonstances = ""; soins = emptySet(); temoins = ""
        suite = "a_preciser"; complement = ""; erreur = null
        jour = AccidentEleve.jour(Instant.now()); heure = AccidentEleve.heure(Instant.now())
    }

    Column(Modifier.verticalScroll(rememberScrollState()), verticalArrangement = Arrangement.spacedBy(8.dp)) {
        Titre("Déclarer un accident")
        Text(AccidentEleve.RAPPEL, style = MaterialTheme.typography.bodySmall)
        if (envoye) {
            Text(if (dejaRecue) AccidentEleve.DEJA_RECUE else AccidentEleve.ENVOYE, Modifier.semantics { liveRegion = LiveRegionMode.Polite }.testTag("accident-envoye"), style = MaterialTheme.typography.titleMedium)
            Text(AccidentEleve.SUR_LE_WEB)
            Button(onClick = { vider(); envoye = false }, modifier = Modifier.heightIn(min = 48.dp)) { Text("Déclarer un autre accident") }
            return@Column
        }
        val choisi = eleve
        if (choisi == null) {
            OutlinedTextField(saisie, { saisie = it }, label = { Text("Nom de l'élève") }, singleLine = true, modifier = Modifier.fillMaxWidth().testTag("accident-recherche"))
            OutlinedButton(onClick = { terme = saisie.trim() }, enabled = saisie.trim().length >= 2, modifier = Modifier.heightIn(min = 48.dp).testTag("accident-chercher")) { Text("Chercher") }
            if (terme.isNotEmpty()) Chargeur("accident-eleves-$terme", modele::sessionPerdue, {
                Lecture(modele.client!!.chercherEleves(terme), false, System.currentTimeMillis())
            }) { liste, _ ->
                if (liste.isEmpty()) Text("Aucun élève trouvé.")
                liste.take(20).forEach { e ->
                    Text(
                        AccidentEleve.nomComplet(e),
                        Modifier.fillMaxWidth().clickable(role = Role.Button) { eleve = e }.heightIn(min = 48.dp).padding(vertical = 12.dp).testTag("accident-eleve-${e.id}"),
                    )
                }
            }
        } else {
            Row(verticalAlignment = Alignment.CenterVertically) {
                Text(AccidentEleve.nomComplet(choisi), Modifier.weight(1f), style = MaterialTheme.typography.titleMedium)
                TextButton(onClick = { eleve = null }, modifier = Modifier.heightIn(min = 48.dp)) { Text("Changer") }
            }
        }
        OutlinedTextField(jour, { jour = it }, label = { Text("Date (JJ/MM/AAAA)") }, singleLine = true, modifier = Modifier.fillMaxWidth())
        OutlinedTextField(heure, { heure = it }, label = { Text("Heure (HH:MM)") }, singleLine = true, modifier = Modifier.fillMaxWidth())
        OutlinedTextField(lieu, { lieu = it }, label = { Text("Lieu") }, singleLine = true, modifier = Modifier.fillMaxWidth().testTag("accident-lieu"))
        OutlinedTextField(circonstances, { circonstances = it }, label = { Text("Circonstances (les faits)") }, minLines = 3, modifier = Modifier.fillMaxWidth().testTag("accident-circonstances"))
        Text("Premiers soins", style = MaterialTheme.typography.titleMedium)
        AccidentEleve.SOINS.forEach { (code, libelle) ->
            Row(
                Modifier.fillMaxWidth().heightIn(min = 48.dp).clickable(role = Role.Checkbox) { soins = if (code in soins) soins - code else soins + code },
                verticalAlignment = Alignment.CenterVertically,
            ) {
                Checkbox(checked = code in soins, onCheckedChange = null)
                Text(libelle, Modifier.padding(start = 8.dp))
            }
        }
        OutlinedTextField(temoins, { temoins = it }, label = { Text("Témoins (facultatif)") }, modifier = Modifier.fillMaxWidth())
        Text("Suites", style = MaterialTheme.typography.titleMedium)
        AccidentEleve.SUITES.forEach { (code, libelle) ->
            FilterChip(selected = suite == code, onClick = { suite = code }, label = { Text(libelle) }, modifier = Modifier.heightIn(min = 48.dp))
        }
        OutlinedTextField(complement, { complement = it }, label = { Text("Complément (famille prévenue, etc.)") }, modifier = Modifier.fillMaxWidth())
        MessageErreur(erreur)
        Button(
            enabled = !envoi,
            modifier = Modifier.fillMaxWidth().heightIn(min = 48.dp).testTag("accident-envoyer"),
            onClick = {
                erreur = AccidentEleve.erreur(eleve?.id, jour, heure, lieu, circonstances, temoins, complement, Instant.now())
                if (erreur == null) confirmer = true
            },
        ) { Text("Enregistrer au registre") }
    }
    if (confirmer) AlertDialog(
        properties = DIALOGUE_SECURISE,
        onDismissRequest = { confirmer = false },
        title = { Text("Enregistrer cet accident ?") },
        text = { Text("${eleve?.let(AccidentEleve::nomComplet).orEmpty()}, le $jour à $heure.") },
        confirmButton = {
            TextButton(modifier = Modifier.testTag("accident-confirmer"), onClick = {
                confirmer = false
                val e = eleve ?: return@TextButton
                val quand = AccidentEleve.instant(jour, heure) ?: return@TextButton
                val corps = SaisieAccident(e.id, quand, lieu.trim(), circonstances.trim(), AccidentEleve.SOINS.map { it.first }.filter { it in soins }, temoins.trim(), suite, complement.trim(), "a_faire")
                envoi = true
                erreur = null
                portee.launch {
                    try {
                        dejaRecue = modele.cles.executer(AccidentEleve.intention(corps)) { k -> modele.client!!.declarerAccident(corps, k) }
                        vider()
                        envoye = true
                    } catch (x: ErreurApi.NonAuthentifie) {
                        modele.sessionPerdue()
                    } catch (x: ErreurApi.AppliTropAncienne) {
                        MiseAJour.exiger(x.message)
                    } catch (x: CancellationException) {
                        throw x
                    } catch (x: ErreurApi.HorsLigne) {
                        erreur = AccidentEleve.MESSAGE_COUPURE
                    } catch (x: Exception) {
                        erreur = x.message ?: "La fiche n'a pas pu être enregistrée."
                    } finally {
                        envoi = false
                    }
                }
            }) { Text("Enregistrer") }
        },
        dismissButton = { TextButton(onClick = { confirmer = false }) { Text("Annuler") } },
    )
}
