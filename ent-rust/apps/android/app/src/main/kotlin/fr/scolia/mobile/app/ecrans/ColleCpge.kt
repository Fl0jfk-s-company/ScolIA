package fr.scolia.mobile.app.ecrans

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.Button
import androidx.compose.material3.Card
import androidx.compose.material3.Checkbox
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedButton
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.unit.dp
import fr.scolia.mobile.app.AppModele
import fr.scolia.mobile.app.ui.Chargeur
import fr.scolia.mobile.app.ui.MessageErreur
import fr.scolia.mobile.app.ui.MiseAJour
import fr.scolia.mobile.app.ui.Titre
import fr.scolia.mobile.core.ColleCpge
import fr.scolia.mobile.core.ColleDuJour
import fr.scolia.mobile.core.ErreurApi
import fr.scolia.mobile.core.Lecture
import fr.scolia.mobile.core.MODULE_COLLES
import fr.scolia.mobile.core.MembreColle
import fr.scolia.mobile.core.membresColle
import fr.scolia.mobile.core.mesCollesDuJour
import fr.scolia.mobile.core.noterColle
import fr.scolia.mobile.core.notesColle
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.launch

/**
 * Mes colles (socle 51, PBA4) : les colles du colleur, jour par jour (veille, lendemain),, les élèves du trinôme et leur note (0 à 20, ou absent). Le serveur
 * juge tout. Aucun cache hors ligne : un geste qui n'est pas parti le dit et, rejoué, ne se crée pas deux fois.
 * Le report d'une colle se fait sur le web.
 */
@Composable
fun EcranColles(modele: AppModele) {
    val client = modele.client!!
    var choisie by remember { mutableStateOf<ColleDuJour?>(null) }
    val aujourdhui = remember { ColleCpge.aujourdhui() }
    var jour by remember { mutableStateOf(aujourdhui) }
    Column(Modifier.verticalScroll(rememberScrollState()), verticalArrangement = Arrangement.spacedBy(8.dp)) {
        Titre("Mes colles")
        val colle = choisie
        if (colle == null) {
            Row(Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.spacedBy(8.dp), verticalAlignment = Alignment.CenterVertically) {
                OutlinedButton(onClick = { jour = ColleCpge.decaler(jour, -1) }, Modifier.heightIn(min = 48.dp).testTag("colles-veille")) { Text("Veille") }
                if (jour != aujourdhui) {
                    OutlinedButton(onClick = { jour = aujourdhui }, Modifier.heightIn(min = 48.dp).testTag("colles-aujourdhui")) { Text("Aujourd'hui") }
                }
                OutlinedButton(onClick = { jour = ColleCpge.decaler(jour, 1) }, Modifier.heightIn(min = 48.dp).testTag("colles-lendemain")) { Text("Lendemain") }
            }
            Text(ColleCpge.libelleJour(jour, aujourdhui), style = MaterialTheme.typography.titleMedium, modifier = Modifier.testTag("colles-jour"))
            Chargeur("colles-du-jour-$jour", modele::sessionPerdue, {
                Lecture(ColleCpge.ordonner(client.mesCollesDuJour(if (jour == aujourdhui) null else jour)), false, System.currentTimeMillis())
            }) { l, _ ->
                if (l.isEmpty()) Text("Aucune colle ce jour.", Modifier.testTag("colles-vide"))
                l.forEach { c ->
                    Card(Modifier.fillMaxWidth().testTag("colle-${c.id}")) {
                        Column(Modifier.padding(16.dp), verticalArrangement = Arrangement.spacedBy(4.dp)) {
                            Text(ColleCpge.titre(c), style = MaterialTheme.typography.titleMedium)
                            Text(ColleCpge.detail(c), color = MaterialTheme.colorScheme.onSurfaceVariant)
                            Button(onClick = { choisie = c }, Modifier.heightIn(min = 48.dp).testTag("colle-ouvrir-${c.id}")) { Text("Noter") }
                        }
                    }
                }
                Text("Le report d'une colle se fait sur le web.", color = MaterialTheme.colorScheme.onSurfaceVariant)
            }
        } else {
            OutlinedButton(onClick = { choisie = null }, Modifier.heightIn(min = 48.dp).testTag("colles-retour")) { Text("Mes colles") }
            NotesColle(modele, colle)
        }
    }
}

@Composable
private fun NotesColle(modele: AppModele, colle: ColleDuJour) {
    val client = modele.client!!
    var version by remember { mutableIntStateOf(0) }
    var erreur by remember { mutableStateOf<String?>(null) }
    var resultat by remember { mutableStateOf<String?>(null) }
    val portee = rememberCoroutineScope()

    fun agir(message: String, bloc: suspend () -> Unit) {
        portee.launch {
            try { erreur = null; bloc(); resultat = message; version++ } catch (x: CancellationException) { throw x } catch (x: Exception) {
                when (x) {
                    is ErreurApi.NonAuthentifie -> modele.sessionPerdue()
                    is ErreurApi.AppliTropAncienne -> MiseAJour.exiger(x.message)
                    is ErreurApi.HorsLigne -> erreur = "Pas de réseau : la note n'est pas partie. Réessaie, elle ne sera pas enregistrée deux fois."
                    else -> erreur = x.message
                }
            }
        }
    }

    Text(ColleCpge.titre(colle), style = MaterialTheme.typography.titleLarge)
    resultat?.let { Text(it, Modifier.testTag("colles-resultat"), style = MaterialTheme.typography.titleMedium) }
    MessageErreur(erreur)
    Chargeur("colle-${colle.id}-$version", modele::sessionPerdue, {
        Lecture(client.membresColle(colle.id) to client.notesColle(colle.id), false, System.currentTimeMillis())
    }) { (membres, notes), _ ->
        if (membres.isEmpty()) Text("Aucun élève dans ce trinôme.")
        membres.forEach { m ->
            LigneNote(m, ColleCpge.libelleNote(ColleCpge.noteCourante(m.eleveId, notes))) { texte, absent, appreciation ->
                val corps = ColleCpge.corps(m.eleveId, texte, absent, appreciation)
                agir("Note de ${m.libelle} enregistrée.") {
                    modele.cles.executer(ColleCpge.intention(colle.id, corps)) { k -> client.noterColle(colle.id, corps, k) }
                }
            }
            HorizontalDivider()
        }
    }
}

@Composable
private fun LigneNote(m: MembreColle, actuelle: String, envoyer: (String, Boolean, String) -> Unit) {
    var texte by remember { mutableStateOf("") }
    var absent by remember { mutableStateOf(false) }
    var appreciation by remember { mutableStateOf("") }
    var tente by remember { mutableStateOf(false) }
    val e = ColleCpge.erreurSaisie(texte, absent, appreciation)
    Column(Modifier.testTag("colle-eleve-${m.eleveId}"), verticalArrangement = Arrangement.spacedBy(4.dp)) {
        Text(m.libelle, style = MaterialTheme.typography.titleMedium)
        Text(actuelle, color = MaterialTheme.colorScheme.onSurfaceVariant, modifier = Modifier.testTag("colle-note-${m.eleveId}"))
        Row(verticalAlignment = Alignment.CenterVertically) {
            Checkbox(absent, { absent = it }, Modifier.testTag("colle-absent-${m.eleveId}"))
            Text("Absent")
        }
        if (!absent) {
            OutlinedTextField(
                texte, { texte = it }, label = { Text("Note sur 20") },
                isError = tente && e != null, supportingText = { if (tente && e != null) Text(e) },
                singleLine = true, modifier = Modifier.fillMaxWidth().testTag("colle-saisie-${m.eleveId}"),
            )
        }
        OutlinedTextField(
            appreciation, { appreciation = it }, label = { Text("Appréciation (facultatif)") },
            minLines = 2, modifier = Modifier.fillMaxWidth().testTag("colle-appreciation-${m.eleveId}"),
        )
        Button(
            onClick = { tente = true; if (e == null) { envoyer(texte, absent, appreciation); texte = ""; appreciation = ""; absent = false; tente = false } },
            Modifier.heightIn(min = 48.dp).testTag("colle-envoyer-${m.eleveId}"),
        ) { Text("Enregistrer") }
    }
}

/** Écran du module (registre). */
val ecranColles = EcranDeclare(MODULE_COLLES) { m, _, _ -> EcranColles(m) }
