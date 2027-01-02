package fr.scolia.mobile.app.ecrans

import androidx.activity.compose.BackHandler
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.Button
import androidx.compose.material3.Card
import androidx.compose.material3.FilterChip
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.rememberUpdatedState
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.unit.dp
import androidx.lifecycle.Lifecycle
import androidx.lifecycle.compose.LocalLifecycleOwner
import androidx.lifecycle.repeatOnLifecycle
import fr.scolia.mobile.app.AppModele
import fr.scolia.mobile.app.ui.DIALOGUE_SECURISE
import fr.scolia.mobile.app.ui.MessageErreur
import fr.scolia.mobile.core.BoiteDiscrete
import fr.scolia.mobile.core.CarteDocument
import fr.scolia.mobile.core.CharteMessagerie
import fr.scolia.mobile.core.EnfantFamille
import fr.scolia.mobile.core.ErreurApi
import fr.scolia.mobile.core.MessagerieComplements
import fr.scolia.mobile.core.accepterCharteMessagerie
import fr.scolia.mobile.core.boitesDiscretes
import fr.scolia.mobile.core.MaRestriction
import fr.scolia.mobile.core.maRestriction
import fr.scolia.mobile.core.demanderReexamen
import fr.scolia.mobile.core.charteMessagerie
import fr.scolia.mobile.core.ecrireDiscretement
import fr.scolia.mobile.core.ecrireMotFamille
import fr.scolia.mobile.core.enfantsMessagerie
import fr.scolia.mobile.core.fluxMessages
import fr.scolia.mobile.core.octetsCarteDocument
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch

/** Geste d'écriture : un seul envoi à la fois, erreur affichée, session perdue traitée. */
private suspend fun tenterGeste(modele: AppModele, erreur: (String?) -> Unit, action: suspend () -> Unit) {
    erreur(null)
    try {
        action()
    } catch (e: ErreurApi.NonAuthentifie) {
        modele.sessionPerdue()
    } catch (e: CancellationException) {
        throw e
    } catch (e: Exception) {
        erreur(e.message ?: "Envoi impossible.")
    }
}

/** Charte de messagerie à accepter (MSG-129) ; rien tant qu'elle l'est déjà ou que la lecture échoue. */
@Composable
internal fun BandeauCharteMobile(modele: AppModele) {
    val client = modele.client ?: return
    val portee = rememberCoroutineScope()
    var charte by remember { mutableStateOf<CharteMessagerie?>(null) }
    var erreur by remember { mutableStateOf<String?>(null) }
    LaunchedEffect(Unit) {
        try {
            charte = client.charteMessagerie()
        } catch (e: CancellationException) {
            throw e
        } catch (_: Exception) {
        }
    }
    val c = charte ?: return
    if (c.acceptee) return
    Card(Modifier.fillMaxWidth().padding(vertical = 4.dp).testTag("charte-messagerie")) {
        Column(Modifier.padding(12.dp)) {
            Text("Charte de la messagerie", style = MaterialTheme.typography.titleMedium)
            Text(c.texte)
            MessageErreur(erreur)
            Button(
                onClick = {
                    portee.launch {
                        tenterGeste(modele, { erreur = it }) {
                            client.accepterCharteMessagerie(c.version)
                            charte = c.copy(acceptee = true)
                        }
                    }
                },
                modifier = Modifier.heightIn(min = 48.dp).testTag("charte-accepter"),
            ) { Text("J'accepte") }
        }
    }
}

/** Envoi limité par la direction : son message, et la demande de réexamen (une fois par 30 jours). */
@Composable
internal fun BandeauRestrictionMobile(modele: AppModele) {
    val client = modele.client ?: return
    val portee = rememberCoroutineScope()
    var restriction by remember { mutableStateOf<MaRestriction?>(null) }
    var demande by remember { mutableStateOf("") }
    var erreur by remember { mutableStateOf<String?>(null) }
    var version by remember { mutableStateOf(0) }
    LaunchedEffect(version) {
        try {
            restriction = client.maRestriction()
        } catch (e: CancellationException) {
            throw e
        } catch (_: Exception) {
        }
    }
    val r = restriction ?: return
    Card(Modifier.fillMaxWidth().padding(vertical = 4.dp).testTag("restriction-messagerie")) {
        Column(Modifier.padding(12.dp)) {
            Text(r.information)
            r.derniereReponse?.let { Text("Réponse à votre demande : $it") }
            if (r.demandeEnAttente) Text("Votre demande de réexamen est en cours.")
            if (r.peutDemander) {
                OutlinedTextField(demande, { demande = it }, label = { Text("Votre demande de réexamen") }, modifier = Modifier.fillMaxWidth())
                MessageErreur(erreur)
                Button(
                    enabled = demande.isNotBlank(),
                    onClick = {
                        portee.launch {
                            tenterGeste(modele, { erreur = it }) {
                                client.demanderReexamen(demande.trim())
                                demande = ""
                                version++
                            }
                        }
                    },
                    modifier = Modifier.heightIn(min = 48.dp),
                ) { Text("Demander un réexamen") }
            }
        }
    }
}

/** Mot de la famille à l'établissement (MSG-121), avec confirmation avant l'envoi. */
@Composable
internal fun MotFamilleMobile(modele: AppModele) {
    val client = modele.client ?: return
    val portee = rememberCoroutineScope()
    var ouvert by remember { mutableStateOf(false) }
    var enfants by remember { mutableStateOf<List<EnfantFamille>>(emptyList()) }
    var eleve by remember { mutableStateOf<String?>(null) }
    var objet by remember { mutableStateOf("information") }
    var corps by remember { mutableStateOf("") }
    var confirmer by remember { mutableStateOf(false) }
    var envoi by remember { mutableStateOf(false) }
    var erreur by remember { mutableStateOf<String?>(null) }
    var fait by remember { mutableStateOf<String?>(null) }
    if (!ouvert) {
        Button(onClick = { ouvert = true; fait = null }, modifier = Modifier.heightIn(min = 48.dp).testTag("mot-famille")) {
            Text("Écrire un mot à l'établissement")
        }
        fait?.let { Text(it) }
        return
    }
    LaunchedEffect(Unit) {
        tenterGeste(modele, { erreur = it }) {
            enfants = client.enfantsMessagerie()
            if (enfants.size == 1) eleve = enfants.first().id
        }
    }
    Column(Modifier.fillMaxWidth()) {
        enfants.forEach { e ->
            FilterChip(selected = eleve == e.id, onClick = { eleve = e.id }, label = { Text(e.prenom) }, modifier = Modifier.heightIn(min = 48.dp))
        }
        MessagerieComplements.OBJETS_MOT.forEach { (code, libelle) ->
            FilterChip(selected = objet == code, onClick = { objet = code }, label = { Text(libelle) }, modifier = Modifier.heightIn(min = 48.dp))
        }
        OutlinedTextField(corps, { corps = it.take(2000) }, label = { Text("Votre mot") }, minLines = 3, modifier = Modifier.fillMaxWidth().testTag("mot-famille-texte"))
        MessageErreur(erreur)
        Button(onClick = { confirmer = true }, enabled = eleve != null && corps.isNotBlank() && !envoi, modifier = Modifier.heightIn(min = 48.dp)) { Text("Envoyer") }
        TextButton(onClick = { ouvert = false }, modifier = Modifier.heightIn(min = 48.dp)) { Text("Annuler") }
    }
    if (confirmer) {
        AlertDialog(
            properties = DIALOGUE_SECURISE,
            onDismissRequest = { confirmer = false },
            title = { Text("Envoyer ce mot ?") },
            text = { Text(corps.take(300)) },
            confirmButton = {
                TextButton(onClick = {
                    confirmer = false
                    val id = eleve ?: return@TextButton
                    envoi = true
                    portee.launch {
                        tenterGeste(modele, { erreur = it }) {
                            val texte = corps.trim()
                            modele.cles.executer("mot-famille:$id:$objet:$texte") { k -> client.ecrireMotFamille(id, objet, texte, k) }
                            corps = ""
                            ouvert = false
                            fait = "Mot envoyé à l'établissement."
                        }
                        envoi = false
                    }
                }) { Text("Envoyer") }
            },
            dismissButton = { TextButton(onClick = { confirmer = false }) { Text("Annuler") } },
        )
    }
}

/** Écriture discrète d'un élève (MSG-128). Absente quand aucune boîte n'est ouverte à ce geste. */
@Composable
internal fun EcritureDiscreteMobile(modele: AppModele) {
    val client = modele.client ?: return
    val portee = rememberCoroutineScope()
    var boites by remember { mutableStateOf<List<BoiteDiscrete>>(emptyList()) }
    var choix by remember { mutableStateOf<String?>(null) }
    var message by remember { mutableStateOf("") }
    var confirmer by remember { mutableStateOf(false) }
    var envoi by remember { mutableStateOf(false) }
    var erreur by remember { mutableStateOf<String?>(null) }
    var fait by remember { mutableStateOf<String?>(null) }
    LaunchedEffect(Unit) {
        try {
            boites = client.boitesDiscretes()
        } catch (e: CancellationException) {
            throw e
        } catch (_: Exception) {
        }
    }
    if (boites.isEmpty()) return
    Column(Modifier.fillMaxWidth().testTag("ecriture-discrete")) {
        Text("Écrire en privé", style = MaterialTheme.typography.titleMedium)
        Text("Tes parents ne voient pas ce message.")
        boites.forEach { b ->
            FilterChip(selected = choix == b.boiteId, onClick = { choix = b.boiteId }, label = { Text(b.libelle) }, modifier = Modifier.heightIn(min = 48.dp))
        }
        boites.firstOrNull { it.boiteId == choix }?.let { b ->
            b.messageAccueil?.let { Text(it, style = MaterialTheme.typography.bodySmall) }
            if (b.bandeauUrgence.isNotBlank()) Text(b.bandeauUrgence, color = MaterialTheme.colorScheme.error)
        }
        OutlinedTextField(message, { message = it.take(5000) }, label = { Text("Ton message") }, minLines = 3, modifier = Modifier.fillMaxWidth())
        BoutonDictee { dicte -> message = fr.scolia.mobile.core.Dictee.ajouter(message, dicte, 5000) }
        MessageErreur(erreur)
        fait?.let { Text(it) }
        Button(onClick = { confirmer = true }, enabled = choix != null && message.isNotBlank() && !envoi, modifier = Modifier.heightIn(min = 48.dp)) { Text("Envoyer en privé") }
    }
    if (confirmer) {
        AlertDialog(
            properties = DIALOGUE_SECURISE,
            onDismissRequest = { confirmer = false },
            title = { Text("Envoyer ce message ?") },
            text = { Text(message.take(300)) },
            confirmButton = {
                TextButton(onClick = {
                    confirmer = false
                    val id = choix ?: return@TextButton
                    envoi = true
                    portee.launch {
                        tenterGeste(modele, { erreur = it }) {
                            val texte = message.trim()
                            modele.cles.executer("discret:$id:$texte") { k -> client.ecrireDiscretement(id, texte, k) }
                            message = ""
                            fait = "Message envoyé. La réponse arrivera dans ta messagerie."
                        }
                        envoi = false
                    }
                }) { Text("Envoyer") }
            },
            dismissButton = { TextButton(onClick = { confirmer = false }) { Text("Annuler") } },
        )
    }
}

/** M12 : attente longue du flux tant que l'écran est au premier plan ; `relire` quand le contenu a changé. */
@Composable
internal fun SuivreFluxMessages(modele: AppModele, filId: String?, relire: () -> Unit) {
    val cycle = LocalLifecycleOwner.current
    val rappel by rememberUpdatedState(relire)
    LaunchedEffect(filId) {
        cycle.lifecycle.repeatOnLifecycle(Lifecycle.State.RESUMED) {
            var curseur: String? = null
            while (true) {
                val client = modele.client ?: break
                var pause = MessagerieComplements.PAUSE_FLUX_MS
                try {
                    val flux = client.fluxMessages(curseur)
                    if (curseur != null && MessagerieComplements.aRelire(flux, filId)) rappel()
                    curseur = flux.curseur
                } catch (e: ErreurApi.NonAuthentifie) {
                    modele.sessionPerdue()
                    break
                } catch (e: CancellationException) {
                    throw e
                } catch (_: Exception) {
                    pause = MessagerieComplements.PAUSE_ECHEC_MS
                }
                delay(pause)
            }
        }
    }
}

/** Document du coffre joint à un message : ouvert en mémoire, le type est lu dans ses octets. */
@Composable
internal fun DocumentJoint(modele: AppModele, carte: CarteDocument, retour: () -> Unit) {
    val client = modele.client ?: return
    var octets by remember(carte.id) { mutableStateOf<ByteArray?>(null) }
    var erreur by remember(carte.id) { mutableStateOf<String?>(null) }
    BackHandler { retour() }
    LaunchedEffect(carte.id) {
        tenterGeste(modele, { erreur = it }) { octets = client.octetsCarteDocument(carte.id) }
    }
    val o = octets
    if (o == null) {
        TextButton(onClick = retour, modifier = Modifier.heightIn(min = 48.dp)) { Text("Retour au message") }
        MessageErreur(erreur)
        if (erreur == null) Text("Chargement du document.")
        return
    }
    Visionneuse(modele, carte.id, carte.titre ?: "Document", MessagerieComplements.typeDocument(o), "Retour au message", { o }, retour)
}
