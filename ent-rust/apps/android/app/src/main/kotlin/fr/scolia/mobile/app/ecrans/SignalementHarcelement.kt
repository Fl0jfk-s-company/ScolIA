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
import fr.scolia.mobile.core.*
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.launch

// Socle 13 : signaler un harcèlement. Rien n'est gardé sur le téléphone.

val ecranSignalementHarcelement = EcranDeclare(SignalementHarcelement.MODULE) { m, c, _ -> EcranSignalementHarcelement(m, c.espace.profil) }

@Composable
fun EcranSignalementHarcelement(modele: AppModele, profil: Profil) {
    var nature by remember { mutableStateOf<String?>(null) }
    var cadre by remember { mutableStateOf<String?>(null) }
    var recit by remember { mutableStateOf("") }
    var eleve by remember { mutableStateOf<EleveCherche?>(null) }
    var enfant by remember { mutableStateOf<String?>(null) }
    var anonyme by remember { mutableStateOf(false) }
    var temoin by remember { mutableStateOf(false) }
    var erreur by remember { mutableStateOf<String?>(null) }
    var accuse by remember { mutableStateOf<AccuseSignalement?>(null) }
    var confirmer by remember { mutableStateOf(false) }
    var envoi by remember { mutableStateOf(false) }
    var version by remember { mutableStateOf(0) }
    val portee = rememberCoroutineScope()

    Column(Modifier.verticalScroll(rememberScrollState()), verticalArrangement = Arrangement.spacedBy(8.dp)) {
        Titre("Signaler un harcèlement")
        Text(SignalementHarcelement.URGENCE, style = MaterialTheme.typography.bodySmall)
        val a = accuse
        if (a != null) {
            Text("${a.numero} : ${a.texte}", Modifier.semantics { liveRegion = LiveRegionMode.Polite }.testTag("harcelement-accuse"), style = MaterialTheme.typography.titleMedium)
            Button(onClick = { accuse = null }, modifier = Modifier.heightIn(min = 48.dp)) { Text("Faire un autre signalement") }
        } else {
            Text("De quoi s'agit-il ?", style = MaterialTheme.typography.titleMedium)
            SignalementHarcelement.NATURES.forEach { (code, libelle) ->
                FilterChip(selected = nature == code, onClick = { nature = code }, label = { Text(libelle) }, modifier = Modifier.heightIn(min = 48.dp))
            }
            Text("Où cela se passe-t-il ?", style = MaterialTheme.typography.titleMedium)
            SignalementHarcelement.CADRES.forEach { (code, libelle) ->
                FilterChip(selected = cadre == code, onClick = { cadre = code }, label = { Text(libelle) }, modifier = Modifier.heightIn(min = 48.dp))
            }
            OutlinedTextField(recit, { recit = it }, label = { Text("Les faits") }, minLines = 4, modifier = Modifier.fillMaxWidth().testTag("harcelement-recit"))
            if (profil == Profil.PERSONNEL) {
                Text("Élève concerné (facultatif)", style = MaterialTheme.typography.titleMedium)
                ChoixEleve(modele, eleve, { eleve = it }, "harcelement")
            }
            if (profil == Profil.FAMILLE) {
                Text("Votre enfant concerné (facultatif)", style = MaterialTheme.typography.titleMedium)
                Chargeur("harcelement-enfants", modele::sessionPerdue, { modele.lecteur!!.lire(Chemins.ENFANTS, Chemins.listeEnfants) }) { enfants, _ ->
                    FilterChip(selected = enfant == null, onClick = { enfant = null }, label = { Text("Je ne le précise pas") }, modifier = Modifier.heightIn(min = 48.dp))
                    enfants.forEach { e ->
                        FilterChip(selected = enfant == e.id, onClick = { enfant = e.id }, label = { Text("${e.prenom} ${e.nom}") }, modifier = Modifier.heightIn(min = 48.dp))
                    }
                }
            }
            listOf(Triple("J'en suis témoin", temoin, { temoin = !temoin }), Triple("Ne pas donner mon nom", anonyme, { anonyme = !anonyme })).forEach { (libelle, coche, basculer) ->
                Row(Modifier.fillMaxWidth().heightIn(min = 48.dp).clickable(role = Role.Checkbox, onClick = basculer), verticalAlignment = Alignment.CenterVertically) {
                    Checkbox(checked = coche, onCheckedChange = null)
                    Text(libelle, Modifier.padding(start = 8.dp))
                }
            }
            MessageErreur(erreur)
            Button(
                enabled = !envoi,
                modifier = Modifier.fillMaxWidth().heightIn(min = 48.dp).testTag("harcelement-envoyer"),
                onClick = {
                    erreur = SignalementHarcelement.erreur(nature, cadre, recit)
                    if (erreur == null) confirmer = true
                },
            ) { Text("Envoyer le signalement") }
        }
        Chargeur("harcelement-miens-$version", modele::sessionPerdue, {
            Lecture(modele.client!!.mesSignalementsHarcelement(), false, System.currentTimeMillis())
        }) { liste, _ ->
            if (liste.isNotEmpty()) Text("Mes signalements", style = MaterialTheme.typography.titleMedium)
            liste.forEach { s -> Text("${s.numero} · ${SignalementHarcelement.libelleNature(s.nature)} · reçu le ${Sorties.dateHeure(s.recuLe)}") }
        }
    }
    if (confirmer) Confirmation("Envoyer ce signalement ?", "Il est transmis aux personnes chargées de le traiter.", "Envoyer", "harcelement-confirmer", { confirmer = false }) {
        confirmer = false
        val corps = SaisieSignalement(nature ?: return@Confirmation, cadre ?: return@Confirmation, recit.trim(), eleve?.id ?: enfant, anonyme, temoin)
        envoi = true
        portee.launch {
            var recu: AccuseSignalement? = null
            erreur = executerGeste(modele, SignalementHarcelement.MESSAGE_COUPURE) {
                recu = modele.cles.executer(SignalementHarcelement.intention(corps)) { k -> modele.client!!.signalerHarcelement(corps, k) }
            }
            envoi = false
            val r = recu ?: return@launch
            accuse = r
            nature = null; cadre = null; recit = ""; eleve = null; enfant = null; anonyme = false; temoin = false
            version++
        }
    }
}
