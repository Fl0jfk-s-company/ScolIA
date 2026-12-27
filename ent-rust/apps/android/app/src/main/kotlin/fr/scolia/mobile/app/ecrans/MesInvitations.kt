package fr.scolia.mobile.app.ecrans

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.Button
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedButton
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
import androidx.compose.ui.unit.dp
import fr.scolia.mobile.app.AppModele
import fr.scolia.mobile.app.ui.Chargeur
import fr.scolia.mobile.app.ui.DIALOGUE_SECURISE
import fr.scolia.mobile.app.ui.MessageErreur
import fr.scolia.mobile.app.ui.MiseAJour
import fr.scolia.mobile.app.ui.Titre
import fr.scolia.mobile.core.ErreurApi
import fr.scolia.mobile.core.InvitationRecue
import fr.scolia.mobile.core.Lecture
import fr.scolia.mobile.core.MesInvitations
import fr.scolia.mobile.core.ReponseEvenement
import fr.scolia.mobile.core.mesInvitations
import fr.scolia.mobile.core.repondreInvitation
import kotlinx.coroutines.launch

/** Déclaration de l'écran « Mes invitations » (une ligne dans [RegistreEcrans]). */
val ecranMesInvitations = EcranDeclare(MesInvitations.MODULE) { m, _, _ -> EcranMesInvitations(m) }

@Composable
fun EcranMesInvitations(modele: AppModele) {
    val client = modele.client!!
    Column(Modifier.verticalScroll(rememberScrollState()), verticalArrangement = Arrangement.spacedBy(8.dp)) {
        Titre("Mes invitations")
        Chargeur("mes-invitations", modele::sessionPerdue, {
            Lecture(MesInvitations.ordonner(client.mesInvitations()), false, System.currentTimeMillis())
        }) { l, recharger ->
            if (l.isEmpty()) Text("Aucune invitation.")
            l.forEach { i ->
                Invitee(modele, i, recharger)
                HorizontalDivider()
            }
        }
    }
}

@Composable
private fun Invitee(modele: AppModele, i: InvitationRecue, recharger: () -> Unit) {
    val client = modele.client!!
    val portee = rememberCoroutineScope()
    var accompagnants by remember(i.id, i.accompagnants) { mutableStateOf(i.accompagnants) }
    var confirmer by remember(i.id) { mutableStateOf<ReponseEvenement?>(null) }
    var envoi by remember(i.id) { mutableStateOf(false) }
    var erreur by remember(i.id) { mutableStateOf<String?>(null) }

    Column(Modifier.testTag("invitation-${i.id}"), verticalArrangement = Arrangement.spacedBy(4.dp)) {
        Text(i.titre, style = MaterialTheme.typography.titleMedium)
        Text(listOfNotNull(MesInvitations.moment(i.debut), i.lieu?.takeIf { it.isNotBlank() }).joinToString(" · "))
        i.message?.takeIf { it.isNotBlank() }?.let { Text(it) }
        Text(MesInvitations.etat(i.etat) + if (i.close) " · réponses closes" else "")
        i.repondreAvant?.let { Text("À répondre avant le ${MesInvitations.moment(it)}") }
        if (i.close) return@Column
        if (i.accompagnantsMax > 0) {
            Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                Text("Accompagnants : $accompagnants sur ${i.accompagnantsMax}")
                OutlinedButton({ accompagnants-- }, enabled = !envoi && accompagnants > 0) { Text("-") }
                OutlinedButton({ accompagnants++ }, enabled = !envoi && accompagnants < i.accompagnantsMax) { Text("+") }
            }
        }
        Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
            Button(
                { confirmer = MesInvitations.reponse(i, true, accompagnants) },
                Modifier.heightIn(min = 48.dp).testTag("invitation-oui-${i.id}"),
                enabled = !envoi,
            ) { Text("Je viens") }
            OutlinedButton(
                { confirmer = MesInvitations.reponse(i, false, 0) },
                Modifier.heightIn(min = 48.dp).testTag("invitation-non-${i.id}"),
                enabled = !envoi,
            ) { Text("Je ne viens pas") }
        }
        erreur?.let { MessageErreur(it) }
    }

    confirmer?.let { r ->
        AlertDialog(
            onDismissRequest = { confirmer = null },
            properties = DIALOGUE_SECURISE,
            title = { Text(i.titre) },
            text = { Text(MesInvitations.confirmation(r)) },
            confirmButton = {
                TextButton({
                    confirmer = null
                    envoi = true
                    erreur = null
                    portee.launch {
                        try {
                            modele.cles.executer(MesInvitations.intention(i.id, r), MesInvitations.famille(i.id)) { k ->
                                client.repondreInvitation(i.id, r, k)
                            }
                            recharger()
                        } catch (e: ErreurApi.NonAuthentifie) {
                            modele.sessionPerdue()
                        } catch (e: ErreurApi.AppliTropAncienne) {
                            MiseAJour.exiger(e.message)
                        } catch (e: kotlinx.coroutines.CancellationException) {
                            throw e
                        } catch (e: Exception) {
                            erreur = e.message ?: "Réponse non enregistrée."
                        } finally {
                            envoi = false
                        }
                    }
                }) { Text("Confirmer") }
            },
            dismissButton = { TextButton({ confirmer = null }) { Text("Annuler") } },
        )
    }
}
