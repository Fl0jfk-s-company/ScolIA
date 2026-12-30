package fr.scolia.mobile.app.ecrans

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.selection.selectable
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.Button
import androidx.compose.material3.Card
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedButton
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.RadioButton
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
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
import fr.scolia.mobile.app.ui.Titre
import fr.scolia.mobile.app.ui.dateFr
import fr.scolia.mobile.core.ErreurApi
import fr.scolia.mobile.core.EtatConnexion
import fr.scolia.mobile.core.Lecture
import fr.scolia.mobile.core.MessagerieGestes
import fr.scolia.mobile.core.MotCarnet
import fr.scolia.mobile.core.Profil
import fr.scolia.mobile.core.carnetEleve
import fr.scolia.mobile.core.corrigerMessage
import fr.scolia.mobile.core.enfantsMessagerie
import fr.scolia.mobile.core.muetConversation
import fr.scolia.mobile.core.retirerMessage
import fr.scolia.mobile.core.signalerConversation
import fr.scolia.mobile.core.signalerMessage
import fr.scolia.mobile.core.signerMot
import fr.scolia.mobile.core.LectureFil
import fr.scolia.mobile.core.SuiviFil
import fr.scolia.mobile.core.cloreFil
import fr.scolia.mobile.core.direFilRegle
import fr.scolia.mobile.core.lectureFil
import fr.scolia.mobile.core.phrasesSuivi
import fr.scolia.mobile.core.relancerFil
import fr.scolia.mobile.core.suiviFil
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.launch

/** Un geste à la fois : erreur affichée telle que le serveur la dit, session perdue traitée. */
@Composable
private fun rememberGesteMessagerie(modele: AppModele): GesteMessagerie {
    val portee = rememberCoroutineScope()
    var envoi by remember { mutableStateOf(false) }
    var erreur by remember { mutableStateOf<String?>(null) }
    var annonce by remember { mutableStateOf<String?>(null) }
    return GesteMessagerie(envoi, erreur, annonce) { intention, apres, appel ->
        if (envoi) return@GesteMessagerie
        envoi = true
        erreur = null
        annonce = null
        portee.launch {
            try {
                annonce = modele.cles.executer(intention) { k -> appel(k) }
                apres()
            } catch (e: ErreurApi.NonAuthentifie) {
                modele.sessionPerdue()
            } catch (e: CancellationException) {
                throw e
            } catch (e: Exception) {
                erreur = e.message
            } finally {
                envoi = false
            }
        }
    }
}

private class GesteMessagerie(
    val envoi: Boolean,
    val erreur: String?,
    val annonce: String?,
    val lancer: (String, () -> Unit, suspend (String) -> String) -> Unit,
)

@Composable
private fun Retour(g: GesteMessagerie) {
    MessageErreur(g.erreur)
    g.annonce?.let { Text(it, Modifier.semantics { liveRegion = LiveRegionMode.Polite }) }
}

/** Sous la conversation : signaler (avec motif) et couper les avis. */
@Composable
fun GestesConversationMobile(modele: AppModele, filId: String, recharger: () -> Unit) {
    val client = modele.client!!
    val g = rememberGesteMessagerie(modele)
    var signaler by remember { mutableStateOf(false) }
    var motif by remember { mutableStateOf(MessagerieGestes.MOTIFS.first().first) }
    Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
        TextButton(
            onClick = { g.lancer("muet:$filId:true", {}) { k -> client.muetConversation(filId, true, k); "Vous ne recevrez plus d'avis pour cette conversation." } },
            modifier = Modifier.heightIn(min = 48.dp),
        ) { Text("Couper les avis") }
        TextButton(
            onClick = { g.lancer("muet:$filId:false", {}) { k -> client.muetConversation(filId, false, k); "Les avis sont réactivés." } },
            modifier = Modifier.heightIn(min = 48.dp),
        ) { Text("Réactiver") }
        OutlinedButton(onClick = { signaler = true }, modifier = Modifier.heightIn(min = 48.dp).testTag("signaler")) { Text("Signaler") }
    }
    Retour(g)
    if (signaler) {
        AlertDialog(
            properties = DIALOGUE_SECURISE,
            onDismissRequest = { signaler = false },
            title = { Text("Signaler cette conversation") },
            text = {
                Column(Modifier.verticalScroll(rememberScrollState())) {
                    Text(MessagerieGestes.DANGER)
                    MessagerieGestes.MOTIFS.forEach { (code, libelle) ->
                        Row(
                            Modifier.fillMaxWidth().heightIn(min = 48.dp).selectable(selected = motif == code, role = Role.RadioButton) { motif = code },
                            verticalAlignment = Alignment.CenterVertically,
                        ) {
                            RadioButton(selected = motif == code, onClick = null)
                            Text(libelle, Modifier.padding(start = 8.dp))
                        }
                    }
                }
            },
            confirmButton = {
                TextButton(onClick = {
                    signaler = false
                    val choisi = motif
                    g.lancer("signaler:$filId:$choisi", recharger) { k -> MessagerieGestes.annonceSignalement(client.signalerConversation(filId, choisi, k)) }
                }) { Text("Signaler") }
            },
            dismissButton = { TextButton(onClick = { signaler = false }) { Text("Annuler") } },
        )
    }
}

/** Sous le message d'une autre personne : le signaler. */
@Composable
fun SignalerMessageMobile(modele: AppModele, filId: String, messageId: String, recharger: () -> Unit) {
    val client = modele.client!!
    val g = rememberGesteMessagerie(modele)
    var ouvert by remember { mutableStateOf(false) }
    var motif by remember { mutableStateOf(MessagerieGestes.MOTIFS.first().first) }
    TextButton(onClick = { ouvert = true }, modifier = Modifier.heightIn(min = 48.dp).testTag("signaler-message-$messageId")) {
        Text("Signaler ce message")
    }
    Retour(g)
    if (ouvert) {
        AlertDialog(
            properties = DIALOGUE_SECURISE,
            onDismissRequest = { ouvert = false },
            title = { Text("Signaler ce message") },
            text = {
                Column(Modifier.verticalScroll(rememberScrollState())) {
                    Text(MessagerieGestes.DANGER)
                    MessagerieGestes.MOTIFS.forEach { (code, libelle) ->
                        Row(
                            Modifier.fillMaxWidth().heightIn(min = 48.dp).selectable(selected = motif == code, role = Role.RadioButton) { motif = code },
                            verticalAlignment = Alignment.CenterVertically,
                        ) {
                            RadioButton(selected = motif == code, onClick = null)
                            Text(libelle, Modifier.padding(start = 8.dp))
                        }
                    }
                }
            },
            confirmButton = {
                TextButton(onClick = {
                    ouvert = false
                    val choisi = motif
                    g.lancer("signaler:$messageId:$choisi", recharger) { k -> MessagerieGestes.annonceSignalement(client.signalerMessage(filId, messageId, choisi, k)) }
                }) { Text("Signaler") }
            },
            dismissButton = { TextButton(onClick = { ouvert = false }) { Text("Annuler") } },
        )
    }
}

/** Sous un message que l'on a écrit : corriger ou retirer (délais jugés par le serveur). */
@Composable
fun GestesMessageMobile(modele: AppModele, messageId: String, corps: String, recharger: () -> Unit) {
    val client = modele.client!!
    val g = rememberGesteMessagerie(modele)
    var corriger by remember { mutableStateOf(false) }
    var retirer by remember { mutableStateOf(false) }
    var texte by remember(messageId) { mutableStateOf(corps) }
    Row {
        TextButton(onClick = { texte = corps; corriger = true }, modifier = Modifier.heightIn(min = 48.dp)) { Text("Corriger") }
        TextButton(onClick = { retirer = true }, modifier = Modifier.heightIn(min = 48.dp)) { Text("Retirer") }
    }
    Retour(g)
    if (corriger) {
        AlertDialog(
            properties = DIALOGUE_SECURISE,
            onDismissRequest = { corriger = false },
            title = { Text("Corriger le message") },
            text = { OutlinedTextField(texte, { texte = it.take(5000) }, label = { Text("Votre message") }, minLines = 3) },
            confirmButton = {
                TextButton(
                    enabled = texte.isNotBlank(),
                    onClick = {
                        corriger = false
                        val nouveau = texte.trim()
                        g.lancer("corriger:$messageId:$nouveau", recharger) { k -> client.corrigerMessage(messageId, nouveau, k); "Message corrigé." }
                    },
                ) { Text("Enregistrer") }
            },
            dismissButton = { TextButton(onClick = { corriger = false }) { Text("Annuler") } },
        )
    }
    if (retirer) {
        AlertDialog(
            properties = DIALOGUE_SECURISE,
            onDismissRequest = { retirer = false },
            title = { Text("Retirer ce message ?") },
            text = { Text("Il ne sera plus lisible par les destinataires ; l'établissement en garde la trace.") },
            confirmButton = {
                TextButton(onClick = {
                    retirer = false
                    g.lancer("retirer:$messageId", recharger) { k -> client.retirerMessage(messageId, k); "Message retiré." }
                }) { Text("Retirer") }
            },
            dismissButton = { TextButton(onClick = { retirer = false }) { Text("Annuler") } },
        )
    }
}

/** Mots du carnet qui attendent la signature de la famille (ou de l'élève majeur). */
@Composable
fun EcranMotsASigner(modele: AppModele, profil: Profil, retour: () -> Unit) {
    val client = modele.client!!
    val g = rememberGesteMessagerie(modele)
    var aConfirmer by remember { mutableStateOf<MotCarnet?>(null) }
    OutlinedButton(onClick = retour, modifier = Modifier.heightIn(min = 48.dp)) { Text("Retour aux messages") }
    Titre("Mots à signer")
    if (profil == Profil.FAMILLE) MotFamilleMobile(modele)
    Retour(g)
    Chargeur("mots-a-signer", modele::sessionPerdue, {
        val eleves = if (profil == Profil.FAMILLE) {
            client.enfantsMessagerie().map { it.id }
        } else {
            listOfNotNull((modele.etat as? EtatConnexion.Connecte)?.me?.eleveId)
        }
        val mots = MessagerieGestes.aSigner(eleves.flatMap { client.carnetEleve(it) })
        Lecture(mots, false, System.currentTimeMillis())
    }) { mots, recharger ->
        if (mots.isEmpty()) Text("Rien à signer.")
        Column(Modifier.verticalScroll(rememberScrollState())) {
            mots.forEach { m ->
                Card(Modifier.fillMaxWidth().padding(vertical = 4.dp)) {
                    Column(Modifier.padding(12.dp)) {
                        Text("${MessagerieGestes.libelleType(m.typeMot)} · ${dateFr(m.creeLe)}", style = MaterialTheme.typography.labelLarge)
                        Text(m.corps)
                        Button(onClick = { aConfirmer = m }, enabled = !g.envoi, modifier = Modifier.heightIn(min = 48.dp).testTag("signer-${m.messageId}")) { Text("Signer") }
                    }
                }
            }
        }
        aConfirmer?.let { m ->
            AlertDialog(
                properties = DIALOGUE_SECURISE,
                onDismissRequest = { aConfirmer = null },
                title = { Text("Signer ce mot ?") },
                text = { Text("Votre signature atteste que vous l'avez lu. Elle ne s'annule pas.") },
                confirmButton = {
                    TextButton(onClick = {
                        aConfirmer = null
                        g.lancer("signer:${m.messageId}", recharger) { k -> client.signerMot(m.messageId, k); "Mot signé." }
                    }) { Text("Signer") }
                },
                dismissButton = { TextButton(onClick = { aConfirmer = null }) { Text("Annuler") } },
            )
        }
    }
}

/** Sous la conversation : où en est-elle (lecture, prise en charge), relancer, clore, « c'est réglé ». */
@Composable
fun SuiviConversationMobile(modele: AppModele, filId: String, nbMessages: Int, recharger: () -> Unit) {
    val client = modele.client!!
    val g = rememberGesteMessagerie(modele)
    var suivi by remember(filId) { mutableStateOf<SuiviFil?>(null) }
    var lecture by remember(filId) { mutableStateOf(LectureFil()) }
    var version by remember(filId) { mutableStateOf(0) }
    var aConfirmer by remember(filId) { mutableStateOf<String?>(null) }
    // Un échec de lecture laisse la conversation utilisable.
    LaunchedEffect(filId, nbMessages, version) {
        try {
            suivi = client.suiviFil(filId)
            lecture = client.lectureFil(filId)
        } catch (e: CancellationException) {
            throw e
        } catch (_: Exception) {
        }
    }
    val s = suivi ?: return
    phrasesSuivi(s, lecture).forEach { Text(it, style = MaterialTheme.typography.bodySmall) }
    s.relanceeLe?.let { Text("Relance envoyée le ${dateFr(it)}.", style = MaterialTheme.typography.bodySmall) }
    if (s.peutRelancer) {
        OutlinedButton(onClick = { aConfirmer = "relance" }, enabled = !g.envoi, modifier = Modifier.heightIn(min = 48.dp)) { Text("Relancer les non-lecteurs") }
    }
    if (s.peutDireRegle) {
        OutlinedButton(onClick = { aConfirmer = "regle" }, enabled = !g.envoi, modifier = Modifier.heightIn(min = 48.dp)) { Text("Merci, c'est réglé") }
    }
    if (s.peutClore) {
        TextButton(onClick = { aConfirmer = "clore" }, enabled = !g.envoi, modifier = Modifier.heightIn(min = 48.dp)) { Text("Clore la conversation") }
    }
    Retour(g)
    aConfirmer?.let { geste ->
        val titre = when (geste) {
            "relance" -> "Envoyer une seule relance aux personnes qui n'ont pas lu ?"
            "regle" -> "Dire que c'est réglé et fermer la conversation ?"
            else -> "Clore la conversation ?"
        }
        AlertDialog(
            properties = DIALOGUE_SECURISE,
            onDismissRequest = { aConfirmer = null },
            title = { Text(titre) },
            confirmButton = {
                TextButton(onClick = {
                    aConfirmer = null
                    g.lancer("$geste:$filId", { version += 1; recharger() }) { k ->
                        when (geste) {
                            "relance" -> {
                                client.relancerFil(filId, k)
                                "La relance est envoyée."
                            }
                            "regle" -> {
                                client.direFilRegle(filId, k)
                                "Merci, la conversation est fermée."
                            }
                            else -> {
                                client.cloreFil(filId, k)
                                "La conversation est close."
                            }
                        }
                    }
                }) { Text("Confirmer") }
            },
            dismissButton = { TextButton(onClick = { aConfirmer = null }) { Text("Annuler") } },
        )
    }
}
