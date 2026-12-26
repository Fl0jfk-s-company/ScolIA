package fr.scolia.mobile.app.ecrans

import androidx.compose.foundation.clickable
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
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.RadioButton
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
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.unit.dp
import fr.scolia.mobile.app.AppModele
import fr.scolia.mobile.app.ui.Chargeur
import fr.scolia.mobile.app.ui.DIALOGUE_SECURISE
import fr.scolia.mobile.app.ui.MessageErreur
import fr.scolia.mobile.app.ui.MiseAJour
import fr.scolia.mobile.app.ui.Titre
import fr.scolia.mobile.core.EcrireEtablissement
import fr.scolia.mobile.core.ErreurApi
import fr.scolia.mobile.core.EtatConnexion
import fr.scolia.mobile.core.Lecture
import fr.scolia.mobile.core.Profil
import fr.scolia.mobile.core.boitesEcrivables
import fr.scolia.mobile.core.ecrireABoite
import kotlinx.coroutines.launch

/** Déclaration de l'écran « Écrire à l'établissement » (une ligne dans [RegistreEcrans]). */
val ecranEcrireEtablissement = EcranDeclare(EcrireEtablissement.MODULE) { m, c, _ -> EcranEcrireEtablissement(m, c) }

// Famille et élève : écrire à un service (vie scolaire, secrétariat…), à propos d'un élève. Le serveur recalcule qui peut écrire à quoi
// et son refus est dit en une phrase ; le texte reste à l'écran tant que l'envoi n'a pas abouti. Rien en cache hors ligne.

@Composable
fun EcranEcrireEtablissement(modele: AppModele, c: EtatConnexion.Connecte) {
    Column(Modifier.verticalScroll(rememberScrollState()), verticalArrangement = Arrangement.spacedBy(8.dp)) {
        Titre("Écrire à l'établissement")
        when (c.espace.profil) {
            Profil.ELEVE -> c.me.eleveId?.let { Redaction(modele, it) } ?: Text("Compte élève non lié.")
            else -> AvecEnfants(modele) { e -> Redaction(modele, e.id, e.prenom) }
        }
    }
}

@Composable
private fun Redaction(modele: AppModele, eleveId: String, prenom: String? = null) {
    val portee = rememberCoroutineScope()
    var boite by remember(eleveId) { mutableStateOf<String?>(null) }
    var sujet by remember(eleveId) { mutableStateOf("") }
    var message by remember(eleveId) { mutableStateOf("") }
    var tente by remember(eleveId) { mutableStateOf(false) }
    var confirmer by remember(eleveId) { mutableStateOf(false) }
    var envoi by remember(eleveId) { mutableStateOf(false) }
    var erreur by remember(eleveId) { mutableStateOf<String?>(null) }
    var envoye by remember(eleveId) { mutableStateOf<String?>(null) }

    Chargeur("boites-$eleveId", modele::sessionPerdue, {
        Lecture(EcrireEtablissement.trier(modele.client!!.boitesEcrivables(eleveId)), false, System.currentTimeMillis())
    }) { boites, _ ->
        if (boites.isEmpty()) {
            Text(EcrireEtablissement.AUCUNE_BOITE, Modifier.testTag("ecrire-etablissement-vide"))
            return@Chargeur
        }
        val choisie = boites.firstOrNull { it.boiteId == boite } ?: boites.singleOrNull()
        val erreurSaisie = EcrireEtablissement.erreur(sujet, message)

        fun envoyer() {
            val b = choisie ?: return
            val corps = EcrireEtablissement.corps(eleveId, sujet, message)
            envoi = true
            portee.launch {
                erreur = null
                try {
                    val r = modele.cles.executer(EcrireEtablissement.intention(b.boiteId, corps), EcrireEtablissement.famille(b.boiteId, eleveId)) { k ->
                        modele.client!!.ecrireABoite(b.boiteId, corps, k)
                    }
                    envoye = EcrireEtablissement.libelleEnvoye(r)
                    sujet = ""
                    message = ""
                    tente = false
                    confirmer = false
                } catch (e: ErreurApi.NonAuthentifie) {
                    modele.sessionPerdue()
                } catch (e: ErreurApi.AppliTropAncienne) {
                    MiseAJour.exiger(e.message)
                } catch (e: ErreurApi.Interdit) {
                    erreur = EcrireEtablissement.REFUS
                } catch (e: ErreurApi.HorsLigne) {
                    erreur = EcrireEtablissement.MESSAGE_COUPURE
                } catch (e: kotlinx.coroutines.CancellationException) {
                    throw e
                } catch (e: Exception) {
                    erreur = e.message ?: "L'envoi n'a pas abouti."
                } finally {
                    envoi = false
                }
            }
        }

        envoye?.let { Text(it, Modifier.testTag("ecrire-etablissement-envoye")) }
        Text(if (prenom != null) "À propos de $prenom. Choisissez le service à qui écrire." else "Choisissez le service à qui écrire.")
        boites.forEach { b ->
            Card(Modifier.fillMaxWidth().clickable(role = Role.RadioButton) { boite = b.boiteId; envoye = null }.testTag("service-${b.boiteId}")) {
                Column(Modifier.padding(12.dp), verticalArrangement = Arrangement.spacedBy(2.dp)) {
                    androidx.compose.foundation.layout.Row(verticalAlignment = androidx.compose.ui.Alignment.CenterVertically) {
                        RadioButton(selected = choisie?.boiteId == b.boiteId, onClick = { boite = b.boiteId; envoye = null })
                        Text(b.libelle, style = MaterialTheme.typography.titleMedium)
                    }
                    EcrireEtablissement.detail(b).takeIf { it.isNotBlank() }?.let { Text(it, style = MaterialTheme.typography.bodySmall) }
                    b.messageAccueil?.takeIf { it.isNotBlank() }?.let { Text(it, style = MaterialTheme.typography.bodyMedium) }
                    if (choisie?.boiteId == b.boiteId) {
                        b.horaires.forEach { Text(EcrireEtablissement.horaire(it), style = MaterialTheme.typography.bodySmall) }
                        if (b.bandeauUrgence.isNotBlank()) Text(b.bandeauUrgence, style = MaterialTheme.typography.bodySmall, color = MaterialTheme.colorScheme.error)
                    }
                }
            }
        }
        OutlinedTextField(sujet, { sujet = it.take(EcrireEtablissement.MAX_SUJET) }, label = { Text("Objet") }, singleLine = true, modifier = Modifier.fillMaxWidth().testTag("ecrire-etablissement-objet"))
        OutlinedTextField(message, { message = it.take(EcrireEtablissement.MAX_MESSAGE) }, label = { Text("Message") }, minLines = 4, modifier = Modifier.fillMaxWidth().testTag("ecrire-etablissement-message"))
        if (tente && erreurSaisie != null) Text(erreurSaisie, color = MaterialTheme.colorScheme.error)
        if (choisie == null) Text("Choisissez un service pour envoyer.", style = MaterialTheme.typography.bodySmall)
        MessageErreur(erreur)
        Button(
            enabled = !envoi && choisie != null,
            onClick = { tente = true; if (erreurSaisie == null) { erreur = null; confirmer = true } },
            modifier = Modifier.fillMaxWidth().heightIn(min = 48.dp).testTag("ecrire-etablissement-envoyer"),
        ) { Text("Envoyer") }

        if (confirmer && choisie != null) {
            AlertDialog(
                properties = DIALOGUE_SECURISE,
                onDismissRequest = { if (!envoi) confirmer = false },
                title = { Text("Envoyer à ${choisie.libelle} ?") },
                text = {
                    Column(verticalArrangement = Arrangement.spacedBy(4.dp)) {
                        Text(EcrireEtablissement.net(sujet), style = MaterialTheme.typography.titleSmall)
                        Text(EcrireEtablissement.net(message).take(400))
                        MessageErreur(erreur)
                    }
                },
                confirmButton = { TextButton(enabled = !envoi, modifier = Modifier.testTag("ecrire-etablissement-confirmer"), onClick = { envoyer() }) { Text("Envoyer") } },
                dismissButton = { TextButton(enabled = !envoi, onClick = { confirmer = false }) { Text("Retour") } },
            )
        }
    }
}
