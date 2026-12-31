package fr.scolia.mobile.app.ecrans

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.Button
import androidx.compose.material3.Card
import androidx.compose.material3.FilterChip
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
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.unit.dp
import fr.scolia.mobile.app.AppModele
import fr.scolia.mobile.app.ui.Chargeur
import fr.scolia.mobile.app.ui.MessageErreur
import fr.scolia.mobile.app.ui.MiseAJour
import fr.scolia.mobile.app.ui.Titre
import fr.scolia.mobile.core.ErreurApi
import fr.scolia.mobile.core.Lecture
import fr.scolia.mobile.core.LigneSansReponse
import fr.scolia.mobile.core.MODULE_RELANCES_FAMILLES
import fr.scolia.mobile.core.RelancesFamilles
import fr.scolia.mobile.core.lignesSansReponse
import fr.scolia.mobile.core.tracerContact
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.launch

/**
 * Familles à relancer (socle 12, AS5) : les absences restées sans réponse, et la trace d'un contact avec la famille (canal,
 * issue, note interne jamais visible de la famille). Le serveur juge le droit `assiduite.suivre`. Courriers sur le web.
 */
@Composable
fun EcranRelancesFamilles(modele: AppModele) {
    val client = modele.client!!
    var version by remember { mutableIntStateOf(0) }
    var erreur by remember { mutableStateOf<String?>(null) }
    var resultat by remember { mutableStateOf<String?>(null) }
    var ouverte by remember { mutableStateOf<String?>(null) }
    var canal by remember { mutableStateOf("telephone") }
    var issue by remember { mutableStateOf("joint") }
    var note by remember { mutableStateOf("") }
    var enCours by remember { mutableStateOf(false) }
    val portee = rememberCoroutineScope()

    fun envoyer(l: LigneSansReponse) {
        val e = RelancesFamilles.erreurNote(note)
        if (e != null) { erreur = e; return }
        val corps = RelancesFamilles.corps(l.episode, canal, issue, note)
        enCours = true
        portee.launch {
            try {
                erreur = null
                modele.cles.executer(RelancesFamilles.intention(corps)) { k -> client.tracerContact(corps, k) }
                resultat = "Contact tracé pour ${l.nom}."
                ouverte = null
                note = ""
                version++
            } catch (x: CancellationException) {
                throw x
            } catch (x: Exception) {
                when (x) {
                    is ErreurApi.NonAuthentifie -> modele.sessionPerdue()
                    is ErreurApi.AppliTropAncienne -> MiseAJour.exiger(x.message)
                    is ErreurApi.HorsLigne -> erreur = "Pas de réseau : le contact n'est pas enregistré. Réessaie, il ne sera pas tracé deux fois."
                    else -> erreur = x.message
                }
            } finally {
                enCours = false
            }
        }
    }

    Column(Modifier.verticalScroll(rememberScrollState()), verticalArrangement = Arrangement.spacedBy(8.dp)) {
        SectionQualification(modele)
        Titre("Familles à relancer")
        resultat?.let { Text(it, Modifier.testTag("relances-resultat"), style = MaterialTheme.typography.titleMedium) }
        MessageErreur(erreur)
        Chargeur("sans-reponse-$version", modele::sessionPerdue, {
            Lecture(RelancesFamilles.ordonner(client.lignesSansReponse()), false, System.currentTimeMillis())
        }) { l, _ ->
            if (l.isEmpty()) Text("Aucune absence sans réponse.", Modifier.testTag("relances-vide"))
            l.forEach { ligne ->
                val id = ligne.episode.absenceId
                Card(Modifier.fillMaxWidth().testTag("relances-ligne-$id")) {
                    Column(Modifier.padding(16.dp), verticalArrangement = Arrangement.spacedBy(4.dp)) {
                        Text(ligne.nom, style = MaterialTheme.typography.titleMedium)
                        Text(RelancesFamilles.detail(ligne.episode), color = MaterialTheme.colorScheme.onSurfaceVariant)
                        if (ouverte != id) {
                            OutlinedButton(onClick = { ouverte = id; erreur = null }, Modifier.heightIn(min = 48.dp).testTag("relances-tracer-$id")) { Text("Tracer un contact") }
                        } else {
                            Text("Canal")
                            RelancesFamilles.CANAUX.forEach { (code, libelle) ->
                                FilterChip(canal == code, { canal = code }, { Text(libelle) }, Modifier.heightIn(min = 48.dp).testTag("relances-canal-$code"))
                            }
                            Text("Issue")
                            RelancesFamilles.ISSUES.forEach { (code, libelle) ->
                                FilterChip(issue == code, { issue = code }, { Text(libelle) }, Modifier.heightIn(min = 48.dp).testTag("relances-issue-$code"))
                            }
                            OutlinedTextField(
                                note, { note = it }, label = { Text("Note interne (jamais vue de la famille)") },
                                minLines = 2, modifier = Modifier.fillMaxWidth().testTag("relances-note"),
                            )
                            Button(onClick = { envoyer(ligne) }, enabled = !enCours, modifier = Modifier.heightIn(min = 48.dp).testTag("relances-envoyer")) { Text("Enregistrer le contact") }
                            OutlinedButton(onClick = { ouverte = null }, Modifier.heightIn(min = 48.dp)) { Text("Annuler") }
                        }
                    }
                }
            }
            Text("Les courriers aux familles se préparent sur le web.", color = MaterialTheme.colorScheme.onSurfaceVariant)
        }
    }
}

/** Écran du module (registre). */
val ecranRelancesFamilles = EcranDeclare(MODULE_RELANCES_FAMILLES) { m, _, _ -> EcranRelancesFamilles(m) }
