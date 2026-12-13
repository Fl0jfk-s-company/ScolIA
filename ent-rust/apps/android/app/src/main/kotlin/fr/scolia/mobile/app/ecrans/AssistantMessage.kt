package fr.scolia.mobile.app.ecrans

import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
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
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.semantics.LiveRegionMode
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.liveRegion
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.unit.dp
import androidx.fragment.app.FragmentActivity
import fr.scolia.mobile.app.AppModele
import fr.scolia.mobile.app.securite.Verrou
import fr.scolia.mobile.app.ui.Chargeur
import fr.scolia.mobile.app.ui.MessageErreur
import fr.scolia.mobile.app.ui.MiseAJour
import fr.scolia.mobile.core.Assistant
import fr.scolia.mobile.core.AssistantMessage
import fr.scolia.mobile.core.BrouillonIa
import fr.scolia.mobile.core.ErreurApi
import fr.scolia.mobile.core.EleveLigne
import fr.scolia.mobile.core.FicheEleve
import fr.scolia.mobile.core.Lecture
import fr.scolia.mobile.core.abandonnerBrouillon
import fr.scolia.mobile.core.brouillonIa
import fr.scolia.mobile.core.confirmerBrouillon
import fr.scolia.mobile.core.listerEleves
import fr.scolia.mobile.core.preparerMessage
import kotlinx.coroutines.launch

/**
 * Préparer un message avec l'assistant (socle 30, CH7a serveur) : on choisit l'élève, on dit ce que le message doit contenir,
 * l'assistant le rédige, puis une **carte** montre le texte écrit par le serveur. Rien n'est envoyé avant la confirmation, qui
 * demande le déverrouillage de l'appareil (niveau renforcé) puis la session passkey côté serveur. Jamais en cache.
 */
@Composable
fun PreparerMessageAssistant(modele: AppModele, retour: () -> Unit) {
    val client = modele.client!!
    var terme by remember { mutableStateOf("") }
    var lance by remember { mutableStateOf<String?>(null) }
    var eleve by remember { mutableStateOf<EleveLigne?>(null) }
    var consigne by remember { mutableStateOf("") }
    var tente by remember { mutableStateOf(false) }
    var envoi by remember { mutableStateOf(false) }
    var erreur by remember { mutableStateOf<String?>(null) }
    var carte by remember { mutableStateOf<BrouillonIa?>(null) }
    val portee = rememberCoroutineScope()

    val aConfirmer = carte
    if (aConfirmer != null) {
        CarteBrouillon(modele, aConfirmer, retour = { carte = null; consigne = "" }, modifier = Modifier)
        return
    }
    Column(verticalArrangement = Arrangement.spacedBy(8.dp)) {
        TextButton(onClick = retour, modifier = Modifier.heightIn(min = 48.dp)) { Text("‹ Assistant") }
        Text("Préparer un message", style = MaterialTheme.typography.titleLarge)
        val e = eleve
        if (e == null) {
            OutlinedTextField(
                terme, { terme = it }, label = { Text("Nom ou prénom de l'élève concerné") }, singleLine = true,
                modifier = Modifier.fillMaxWidth().testTag("assistant-message-recherche"),
            )
            Button(
                onClick = { lance = terme.trim() }, enabled = FicheEleve.termeRecevable(terme) && terme.isNotBlank(),
                modifier = Modifier.fillMaxWidth().heightIn(min = 48.dp).testTag("assistant-message-chercher"),
            ) { Text("Chercher") }
            val q = lance
            if (q != null) {
                Chargeur("assistant-eleves-$q", modele::sessionPerdue, {
                    Lecture(client.listerEleves(q), false, System.currentTimeMillis())
                }) { liste, _ ->
                    if (liste.eleves.isEmpty()) Text("Aucun élève trouvé.")
                    liste.eleves.forEach { l ->
                        Card(Modifier.fillMaxWidth().heightIn(min = 64.dp).clickable(role = Role.Button) { eleve = l }.testTag("assistant-eleve-${l.id}")) {
                            Column(Modifier.padding(16.dp)) {
                                Text(FicheEleve.nomComplet(l), style = MaterialTheme.typography.titleMedium)
                                l.classe?.let { c -> Text(c, color = MaterialTheme.colorScheme.onSurfaceVariant) }
                            }
                        }
                    }
                }
            }
            return@Column
        }
        Text("À propos de ${e.prenom}", style = MaterialTheme.typography.titleMedium)
        OutlinedTextField(
            consigne, { consigne = it }, label = { Text("Que doit dire le message ?") }, minLines = 4,
            modifier = Modifier.fillMaxWidth().testTag("assistant-message-consigne"),
        )
        BoutonDictee({ consigne = fr.scolia.mobile.core.Dictee.ajouter(consigne, it) })
        Text(AssistantMessage.AIDE_CONSIGNE, style = MaterialTheme.typography.bodySmall, color = MaterialTheme.colorScheme.onSurfaceVariant)
        val erreurSaisie = AssistantMessage.erreurConsigne(consigne)
        if (tente && erreurSaisie != null) Text(erreurSaisie, color = MaterialTheme.colorScheme.error, modifier = Modifier.testTag("assistant-message-erreur-saisie"))
        MessageErreur(erreur)
        Button(
            onClick = {
                tente = true
                if (erreurSaisie != null) return@Button
                envoi = true
                portee.launch {
                    erreur = null
                    try {
                        val m = client.preparerMessage(AssistantMessage.corps(e.id, consigne))
                        carte = client.brouillonIa(m.brouillonId)
                    } catch (x: ErreurApi.NonAuthentifie) {
                        modele.sessionPerdue()
                    } catch (x: ErreurApi.AppliTropAncienne) {
                        MiseAJour.exiger(x.message)
                    } catch (x: kotlinx.coroutines.CancellationException) {
                        throw x
                    } catch (x: Exception) {
                        erreur = x.message
                    } finally {
                        envoi = false
                    }
                }
            },
            enabled = !envoi,
            modifier = Modifier.fillMaxWidth().heightIn(min = 48.dp).testTag("assistant-message-rediger"),
        ) { Text("Rédiger le message") }
        OutlinedButton(onClick = { eleve = null }, modifier = Modifier.fillMaxWidth().heightIn(min = 48.dp)) { Text("Changer d'élève") }
    }
}

/** La carte à confirmer : aperçu écrit par le serveur, confirmation par déverrouillage de l'appareil, abandon. */
@Composable
private fun CarteBrouillon(modele: AppModele, depart: BrouillonIa, retour: () -> Unit, modifier: Modifier) {
    val client = modele.client!!
    val activite = LocalContext.current as? FragmentActivity
    var b by remember { mutableStateOf(depart) }
    var envoi by remember { mutableStateOf(false) }
    var erreur by remember { mutableStateOf<String?>(null) }
    var resultat by remember { mutableStateOf<String?>(null) }
    val portee = rememberCoroutineScope()

    Column(modifier, verticalArrangement = Arrangement.spacedBy(8.dp)) {
        Text("Message à confirmer", style = MaterialTheme.typography.titleLarge)
        resultat?.let { r ->
            Card(Modifier.fillMaxWidth().semantics { liveRegion = LiveRegionMode.Polite }.testTag("assistant-carte-resultat")) {
                Text(r, Modifier.padding(16.dp), style = MaterialTheme.typography.titleMedium)
            }
            Button(onClick = retour, modifier = Modifier.fillMaxWidth().heightIn(min = 48.dp)) { Text("Retour") }
            return@Column
        }
        Text(Assistant.MENTION, style = MaterialTheme.typography.bodySmall, color = MaterialTheme.colorScheme.onSurfaceVariant)
        Card(Modifier.fillMaxWidth().testTag("assistant-carte-apercu")) {
            Text(b.apercu, Modifier.padding(16.dp))
        }
        Text(AssistantMessage.libelleEtat(b.etat), color = MaterialTheme.colorScheme.onSurfaceVariant)
        Text(AssistantMessage.MENTION_CONFIRMATION, color = MaterialTheme.colorScheme.onSurfaceVariant)
        MessageErreur(erreur)
        if (AssistantMessage.peutConfirmer(b)) {
            Button(
                enabled = !envoi,
                modifier = Modifier.fillMaxWidth().heightIn(min = 48.dp).testTag("assistant-carte-confirmer"),
                onClick = {
                    envoi = true
                    portee.launch {
                        erreur = null
                        try {
                            if (AssistantMessage.exigeDeverrouillage(b)) {
                                val ok = activite != null && Verrou(activite).deverrouiller()
                                if (!ok) {
                                    erreur = AssistantMessage.DEVERROUILLAGE_REFUSE
                                    return@launch
                                }
                            }
                            val issue = client.confirmerBrouillon(b.id)
                            if (issue.issue == "execute") {
                                resultat = AssistantMessage.libelleIssue(issue)
                            } else {
                                b = client.brouillonIa(b.id)
                                erreur = AssistantMessage.libelleIssue(issue)
                            }
                        } catch (x: ErreurApi.NonAuthentifie) {
                            modele.sessionPerdue()
                        } catch (x: ErreurApi.AppliTropAncienne) {
                            MiseAJour.exiger(x.message)
                        } catch (x: kotlinx.coroutines.CancellationException) {
                            throw x
                        } catch (x: Exception) {
                            erreur = x.message
                        } finally {
                            envoi = false
                        }
                    }
                },
            ) { Text("Confirmer l'envoi") }
        }
        OutlinedButton(
            enabled = !envoi, modifier = Modifier.fillMaxWidth().heightIn(min = 48.dp).testTag("assistant-carte-abandonner"),
            onClick = {
                envoi = true
                portee.launch {
                    try {
                        client.abandonnerBrouillon(b.id)
                        resultat = AssistantMessage.ABANDONNE
                    } catch (x: ErreurApi.NonAuthentifie) {
                        modele.sessionPerdue()
                    } catch (x: kotlinx.coroutines.CancellationException) {
                        throw x
                    } catch (x: Exception) {
                        erreur = x.message
                    } finally {
                        envoi = false
                    }
                }
            },
        ) { Text("Abandonner") }
    }
}
