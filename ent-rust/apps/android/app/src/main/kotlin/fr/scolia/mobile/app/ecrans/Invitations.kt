package fr.scolia.mobile.app.ecrans

import androidx.compose.ui.semantics.Role
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.Button
import androidx.compose.material3.Card
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.unit.dp
import fr.scolia.mobile.app.AppModele
import fr.scolia.mobile.app.ui.Chargeur
import fr.scolia.mobile.app.ui.DIALOGUE_SECURISE
import fr.scolia.mobile.app.ui.MessageErreur
import fr.scolia.mobile.app.ui.Titre
import fr.scolia.mobile.app.ui.dateFr
import fr.scolia.mobile.core.ErreurApi
import fr.scolia.mobile.core.Invitations
import fr.scolia.mobile.core.Lecture
import fr.scolia.mobile.core.invitation
import fr.scolia.mobile.core.invitations
import fr.scolia.mobile.core.statutInvitation
import kotlinx.coroutines.launch

/** Invitations à un événement : suivre les réponses, publier ou clore la page (après confirmation). */
@Composable
fun EcranInvitations(modele: AppModele) {
    val client = modele.client!!
    var choisie by rememberSaveable { mutableStateOf<String?>(null) }
    val id = choisie
    if (id == null) {
        Chargeur("invitations", modele::sessionPerdue, { Lecture(client.invitations(), false, System.currentTimeMillis()) }) { liste, _ ->
            Column(Modifier.verticalScroll(rememberScrollState()).padding(16.dp), verticalArrangement = Arrangement.spacedBy(8.dp)) {
                Titre("Invitations")
                if (liste.isEmpty()) Text("Aucun événement. La création se fait sur le web.")
                liste.forEach { e ->
                    Card(Modifier.fillMaxWidth().clickable(role = Role.Button) { choisie = e.id }) {
                        Column(Modifier.padding(12.dp)) {
                            Text(e.reglages.titre, style = MaterialTheme.typography.titleMedium)
                            Text("${dateFr(e.reglages.debut)} · ${Invitations.statut(e.statut)}")
                            Text(Invitations.bilan(e))
                        }
                    }
                }
            }
        }
        return
    }
    val portee = rememberCoroutineScope()
    var erreur by remember { mutableStateOf<String?>(null) }
    var confirmer by remember { mutableStateOf<Pair<String, String>?>(null) }
    var envoi by remember { mutableStateOf(false) }
    Chargeur("invitation-$id", modele::sessionPerdue, { Lecture(client.invitation(id), false, System.currentTimeMillis()) }) { d, recharger ->
        val e = d.evenement
        Column(Modifier.verticalScroll(rememberScrollState()).padding(16.dp), verticalArrangement = Arrangement.spacedBy(8.dp)) {
            TextButton(onClick = { choisie = null }) { Text("Tous les événements") }
            Titre(e.reglages.titre)
            Text("${dateFr(e.reglages.debut)} ${e.reglages.lieu}")
            Text("${Invitations.statut(e.statut)} · ${Invitations.bilan(e)}")
            erreur?.let { MessageErreur(it) }
            val geste = Invitations.geste(e.statut)
            Button(onClick = { confirmer = geste }, enabled = !envoi) { Text(geste.second) }
            Text("Réponses (${d.reponses.size})", style = MaterialTheme.typography.titleMedium)
            d.reponses.forEach { r ->
                Text("${r.nom} ${r.prenom} ${r.classe} : ${if (r.presence) "oui, ${r.personnes} personne(s)" else "non"}")
            }
            Text("Sans réponse : ${d.invites.count { it.presence == null }}")
        }
        confirmer?.let { (statut, libelle) ->
            AlertDialog(
                onDismissRequest = { confirmer = null },
                properties = DIALOGUE_SECURISE,
                title = { Text(libelle) },
                text = { Text(e.reglages.titre) },
                confirmButton = {
                    TextButton(onClick = {
                        confirmer = null
                        envoi = true
                        erreur = null
                        portee.launch {
                            try {
                                client.statutInvitation(e.id, statut)
                                recharger()
                            } catch (x: ErreurApi.NonAuthentifie) {
                                modele.sessionPerdue()
                            } catch (x: ErreurApi) {
                                erreur = x.message
                            } finally {
                                envoi = false
                            }
                        }
                    }) { Text("Confirmer") }
                },
                dismissButton = { TextButton(onClick = { confirmer = null }) { Text("Annuler") } },
            )
        }
    }
}
