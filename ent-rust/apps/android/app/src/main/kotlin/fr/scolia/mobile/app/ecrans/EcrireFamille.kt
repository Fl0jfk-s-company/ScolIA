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
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.semantics.LiveRegionMode
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.liveRegion
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.unit.dp
import fr.scolia.mobile.core.MODULE_ECRIRE_FAMILLE
import fr.scolia.mobile.app.AppModele
import fr.scolia.mobile.app.ui.Chargeur
import fr.scolia.mobile.app.ui.DIALOGUE_SECURISE
import fr.scolia.mobile.app.ui.MessageErreur
import fr.scolia.mobile.app.ui.MiseAJour
import fr.scolia.mobile.app.ui.Titre
import fr.scolia.mobile.core.EcrireFamille
import fr.scolia.mobile.core.ErreurApi
import fr.scolia.mobile.core.EleveLigne
import fr.scolia.mobile.core.FicheEleve
import fr.scolia.mobile.core.Lecture
import fr.scolia.mobile.core.apercuDestinataires
import fr.scolia.mobile.core.ecrireALaFamille
import fr.scolia.mobile.core.listerEleves
import kotlinx.coroutines.launch

/**
 * Écrire à la famille d'un élève (socle 16) : on choisit l'élève, l'appli montre **qui recevra le message** (calculé par le
 * serveur : un fil par foyer, exclusions jamais nommées), puis on écrit et on confirme. Le serveur juge de nouveau à l'envoi.
 * Rien en cache hors ligne.
 */
@Composable
fun EcranEcrireFamille(modele: AppModele) {
    val client = modele.client!!
    var terme by remember { mutableStateOf("") }
    var lance by remember { mutableStateOf<String?>(null) }
    var choisi by remember { mutableStateOf<EleveLigne?>(null) }
    val eleve = choisi
    if (eleve != null) {
        RedactionMessage(modele, eleve, retour = { choisi = null })
        return
    }
    Column(Modifier.verticalScroll(rememberScrollState()), verticalArrangement = Arrangement.spacedBy(8.dp)) {
        Titre("Écrire à une famille")
        OutlinedTextField(
            terme, { terme = it }, label = { Text("Nom ou prénom de l'élève") }, singleLine = true,
            modifier = Modifier.fillMaxWidth().testTag("ecrire-recherche"),
        )
        Button(
            onClick = { lance = terme.trim() }, enabled = FicheEleve.termeRecevable(terme) && terme.isNotBlank(),
            modifier = Modifier.fillMaxWidth().heightIn(min = 48.dp).testTag("ecrire-chercher"),
        ) { Text("Chercher") }
        val q = lance
        if (q != null) {
            Chargeur("ecrire-eleves-$q", modele::sessionPerdue, {
                Lecture(client.listerEleves(q), false, System.currentTimeMillis())
            }) { liste, _ ->
                if (liste.eleves.isEmpty()) Text("Aucun élève trouvé.", Modifier.testTag("ecrire-vide"))
                liste.eleves.forEach { e ->
                    Card(Modifier.fillMaxWidth().heightIn(min = 64.dp).clickable(role = Role.Button) { choisi = e }.testTag("ecrire-eleve-${e.id}")) {
                        Column(Modifier.padding(16.dp)) {
                            Text(FicheEleve.nomComplet(e), style = MaterialTheme.typography.titleMedium)
                            e.classe?.let { Text(it, color = MaterialTheme.colorScheme.onSurfaceVariant) }
                        }
                    }
                }
                if (FicheEleve.encore(liste)) Text("Précisez votre recherche pour voir les autres résultats.")
            }
        }
    }
}

@Composable
private fun RedactionMessage(modele: AppModele, eleve: EleveLigne, retour: () -> Unit) {
    val client = modele.client!!
    var sujet by remember { mutableStateOf("") }
    var message by remember { mutableStateOf("") }
    var tente by remember { mutableStateOf(false) }
    var confirmer by remember { mutableStateOf(false) }
    var envoi by remember { mutableStateOf(false) }
    var erreur by remember { mutableStateOf<String?>(null) }
    var resultat by remember { mutableStateOf<String?>(null) }
    val portee = rememberCoroutineScope()
    val erreurSaisie = EcrireFamille.erreur(sujet, message)

    Column(Modifier.verticalScroll(rememberScrollState()), verticalArrangement = Arrangement.spacedBy(8.dp)) {
        TextButton(onClick = retour, modifier = Modifier.heightIn(min = 48.dp)) { Text("‹ Élèves") }
        Titre("Écrire à la famille de ${eleve.prenom}")
        val r = resultat
        if (r != null) {
            Card(Modifier.fillMaxWidth().semantics { liveRegion = LiveRegionMode.Polite }.testTag("ecrire-resultat")) {
                Text(r, Modifier.padding(16.dp), style = MaterialTheme.typography.titleMedium)
            }
            Button(onClick = retour, modifier = Modifier.fillMaxWidth().heightIn(min = 48.dp)) { Text("Retour") }
            return@Column
        }
        Chargeur("apercu-${eleve.id}", modele::sessionPerdue, {
            Lecture(client.apercuDestinataires(eleve.id), false, System.currentTimeMillis())
        }) { apercu, _ ->
            Text(EcrireFamille.resume(apercu, eleve.prenom), Modifier.testTag("ecrire-resume"))
            if (!EcrireFamille.permis(apercu)) return@Chargeur
            EcrireFamille.lignesDestinataires(apercu).forEach { Text(it, color = MaterialTheme.colorScheme.onSurfaceVariant) }
            EcrireFamille.mentionExclus(apercu)?.let { Text(it, color = MaterialTheme.colorScheme.onSurfaceVariant) }
            OutlinedTextField(
                sujet, { sujet = it }, label = { Text("Objet") }, singleLine = true,
                modifier = Modifier.fillMaxWidth().testTag("ecrire-sujet"),
            )
            OutlinedTextField(
                message, { message = it }, label = { Text("Message") }, minLines = 5,
                modifier = Modifier.fillMaxWidth().testTag("ecrire-message"),
            )
            if (tente && erreurSaisie != null) Text(erreurSaisie, color = MaterialTheme.colorScheme.error, modifier = Modifier.testTag("ecrire-erreur"))
            MessageErreur(erreur)
            OutlinedButton(
                onClick = { tente = true; if (erreurSaisie == null) confirmer = true }, enabled = !envoi,
                modifier = Modifier.fillMaxWidth().heightIn(min = 48.dp).testTag("ecrire-envoyer"),
            ) { Text("Envoyer") }
            if (confirmer) {
                AlertDialog(
                    properties = DIALOGUE_SECURISE,
                    onDismissRequest = { if (!envoi) confirmer = false },
                    title = { Text("Envoyer ce message ?") },
                    text = { Text("« ${EcrireFamille.net(sujet)} » sera envoyé à : " + EcrireFamille.lignesDestinataires(apercu).joinToString(" ; ") + ".") },
                    confirmButton = {
                        TextButton(enabled = !envoi, modifier = Modifier.testTag("ecrire-confirmer"), onClick = {
                            envoi = true
                            portee.launch {
                                erreur = null
                                try {
                                    val c = EcrireFamille.corps(eleve.id, sujet, message)
                                    val ouvert = modele.cles.executer(EcrireFamille.intention(c)) { k -> client.ecrireALaFamille(c, k) }
                                    resultat = EcrireFamille.libelleEnvoye(ouvert)
                                } catch (e: ErreurApi.NonAuthentifie) {
                                    modele.sessionPerdue()
                                } catch (e: ErreurApi.AppliTropAncienne) {
                                    MiseAJour.exiger(e.message)
                                } catch (e: kotlinx.coroutines.CancellationException) {
                                    throw e
                                } catch (e: ErreurApi.HorsLigne) {
                                    erreur = EcrireFamille.MESSAGE_COUPURE
                                } catch (e: Exception) {
                                    erreur = e.message
                                } finally {
                                    envoi = false
                                    confirmer = false
                                }
                            }
                        }) { Text("Envoyer") }
                    },
                    dismissButton = { TextButton(enabled = !envoi, onClick = { confirmer = false }) { Text("Annuler") } },
                )
            }
        }
    }
}

/** Écran du module (registre). */
val ecranEcrireFamille = EcranDeclare(MODULE_ECRIRE_FAMILLE) { m, _, _ -> EcranEcrireFamille(m) }
