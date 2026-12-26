package fr.scolia.mobile.app.ecrans

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.Button
import androidx.compose.material3.Card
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
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.unit.dp
import fr.scolia.mobile.app.AppModele
import fr.scolia.mobile.app.ui.Chargeur
import fr.scolia.mobile.app.ui.DIALOGUE_SECURISE
import fr.scolia.mobile.app.ui.MessageErreur
import fr.scolia.mobile.app.ui.MiseAJour
import fr.scolia.mobile.app.ui.Titre
import fr.scolia.mobile.core.ErreurApi
import fr.scolia.mobile.core.Lecture
import fr.scolia.mobile.core.LienEnAttente
import fr.scolia.mobile.core.LiensEnAttente
import fr.scolia.mobile.core.mesLiensEnAttente
import fr.scolia.mobile.core.repondreLienEnAttente
import kotlinx.coroutines.launch

/** Déclaration de l'écran « Mes liens à confirmer » (une ligne dans [RegistreEcrans]). */
val ecranLiensEnAttente = EcranDeclare(LiensEnAttente.MODULE) { m, _, _ -> EcranLiensEnAttente(m) }

// Famille : la personne que l'établissement a déclarée responsable d'un élève confirme ou refuse. Aucun accès n'est ouvert avant sa
// réponse ; le serveur juge que le lien est bien le sien. Une confirmation passe par une fenêtre de confirmation (elle ouvre l'accès au
// dossier d'un enfant). Rien en cache hors ligne.

@Composable
fun EcranLiensEnAttente(modele: AppModele) {
    var message by remember { mutableStateOf<String?>(null) }
    Column(Modifier.verticalScroll(rememberScrollState()), verticalArrangement = Arrangement.spacedBy(8.dp)) {
        Titre("Mes liens à confirmer")
        message?.let { Text(it, style = MaterialTheme.typography.titleMedium, modifier = Modifier.testTag("liens-message")) }
        Chargeur("liens-en-attente", modele::sessionPerdue, {
            Lecture(LiensEnAttente.trier(modele.client!!.mesLiensEnAttente()), false, System.currentTimeMillis())
        }) { liens, recharger ->
            Text(LiensEnAttente.INTRO, style = MaterialTheme.typography.bodyMedium)
            if (liens.isEmpty()) Text(LiensEnAttente.AUCUN, Modifier.testTag("liens-vide"))
            liens.forEach { l -> CarteLienEnAttente(modele, l, { message = it }, recharger) }
        }
    }
}

@Composable
private fun CarteLienEnAttente(modele: AppModele, l: LienEnAttente, surMessage: (String) -> Unit, recharger: () -> Unit) {
    val portee = rememberCoroutineScope()
    var choix by remember(l.id) { mutableStateOf<Boolean?>(null) }
    var envoi by remember(l.id) { mutableStateOf(false) }
    var erreur by remember(l.id) { mutableStateOf<String?>(null) }

    fun repondre(accepter: Boolean) {
        envoi = true
        portee.launch {
            erreur = null
            try {
                modele.cles.executer(LiensEnAttente.intention(l.id, accepter), LiensEnAttente.FAMILLE_INTENTION) { k ->
                    modele.client!!.repondreLienEnAttente(l.id, accepter, k)
                }
                surMessage(LiensEnAttente.messageIssue(accepter))
                choix = null
                recharger()
            } catch (e: ErreurApi.NonAuthentifie) {
                modele.sessionPerdue()
            } catch (e: ErreurApi.AppliTropAncienne) {
                MiseAJour.exiger(e.message)
            } catch (e: ErreurApi.Interdit) {
                erreur = LiensEnAttente.REFUS
            } catch (e: kotlinx.coroutines.CancellationException) {
                throw e
            } catch (e: Exception) {
                erreur = e.message ?: "L'envoi n'a pas abouti."
            } finally {
                envoi = false
            }
        }
    }

    Card(Modifier.fillMaxWidth().testTag("lien-${l.id}")) {
        Column(Modifier.padding(12.dp), verticalArrangement = Arrangement.spacedBy(4.dp)) {
            Text(LiensEnAttente.libelle(l), style = MaterialTheme.typography.titleSmall)
            MessageErreur(if (choix != null) null else erreur)
            Button(
                enabled = !envoi,
                onClick = { erreur = null; choix = true },
                modifier = Modifier.fillMaxWidth().heightIn(min = 48.dp).testTag("lien-confirmer-${l.id}")
                    .semantics { contentDescription = LiensEnAttente.libelleBouton("Confirmer", l) },
            ) { Text("Confirmer") }
            OutlinedButton(
                enabled = !envoi,
                onClick = { erreur = null; choix = false },
                modifier = Modifier.fillMaxWidth().heightIn(min = 48.dp).testTag("lien-refuser-${l.id}")
                    .semantics { contentDescription = LiensEnAttente.libelleBouton("Ce n'est pas moi / Refuser", l) },
            ) { Text("Ce n'est pas moi / Refuser") }
        }
    }
    choix?.let { accepter ->
        AlertDialog(
            properties = DIALOGUE_SECURISE,
            onDismissRequest = { if (!envoi) choix = null },
            title = { Text(if (accepter) "Confirmer ce lien ?" else "Refuser ce lien ?") },
            text = {
                Column(verticalArrangement = Arrangement.spacedBy(4.dp)) {
                    Text(LiensEnAttente.libelle(l))
                    Text(
                        if (accepter) "Vous aurez accès aux informations de cet élève." else "Aucun accès ne sera ouvert et l'établissement en sera informé.",
                        style = MaterialTheme.typography.bodySmall,
                    )
                    MessageErreur(erreur)
                }
            },
            confirmButton = {
                TextButton(enabled = !envoi, modifier = Modifier.testTag("lien-valider"), onClick = { repondre(accepter) }) {
                    Text(if (accepter) "Confirmer" else "Refuser")
                }
            },
            dismissButton = { TextButton(enabled = !envoi, onClick = { choix = null }) { Text("Retour") } },
        )
    }
}
