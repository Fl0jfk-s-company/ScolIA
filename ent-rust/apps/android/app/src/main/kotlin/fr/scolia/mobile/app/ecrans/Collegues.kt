package fr.scolia.mobile.app.ecrans

import android.content.Context
import android.graphics.Bitmap
import android.graphics.BitmapFactory
import android.net.Uri
import android.provider.OpenableColumns
import androidx.activity.compose.BackHandler
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.result.PickVisualMediaRequest
import androidx.activity.result.contract.ActivityResultContracts
import androidx.compose.foundation.Image
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.lazy.rememberLazyListState
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.Button
import androidx.compose.material3.Card
import androidx.compose.material3.Checkbox
import androidx.compose.material3.FilterChip
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedButton
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.asImageBitmap
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.unit.dp
import androidx.lifecycle.Lifecycle
import androidx.lifecycle.compose.LocalLifecycleOwner
import androidx.lifecycle.repeatOnLifecycle
import fr.scolia.mobile.app.AppModele
import fr.scolia.mobile.app.ui.Chargeur
import fr.scolia.mobile.app.ui.DIALOGUE_SECURISE
import fr.scolia.mobile.app.ui.Ligne
import fr.scolia.mobile.app.ui.MessageErreur
import fr.scolia.mobile.app.ui.MiseAJour
import fr.scolia.mobile.app.ui.Titre
import fr.scolia.mobile.core.ColCollegue
import fr.scolia.mobile.core.ColConversation
import fr.scolia.mobile.core.ColDetail
import fr.scolia.mobile.core.ColMessage
import fr.scolia.mobile.core.ColNouveauMessage
import fr.scolia.mobile.core.ColPiece
import fr.scolia.mobile.core.ColPieceBody
import fr.scolia.mobile.core.Collegues
import fr.scolia.mobile.core.ErreurApi
import fr.scolia.mobile.core.Lecture
import fr.scolia.mobile.core.SourceVisio
import fr.scolia.mobile.core.colAnnuaire
import fr.scolia.mobile.core.colConversations
import fr.scolia.mobile.core.colCorriger
import fr.scolia.mobile.core.colCreerSalon
import fr.scolia.mobile.core.colDetail
import fr.scolia.mobile.core.colEcrire
import fr.scolia.mobile.core.colJoindre
import fr.scolia.mobile.core.colMarquerLu
import fr.scolia.mobile.core.colMessages
import fr.scolia.mobile.core.colOuvrirDirecte
import fr.scolia.mobile.core.colReglerAvis
import fr.scolia.mobile.core.colRetirer
import fr.scolia.mobile.core.colRetirerMembre
import fr.scolia.mobile.core.colTelecharger
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext
import java.io.ByteArrayOutputStream
import java.util.Base64

/** Déclaration de l'écran « Collègues » (une ligne dans [RegistreEcrans]). */
val ecranCollegues = EcranDeclare(Collegues.MODULE) { m, c, _ -> EcranCollegues(m, c.me.userId, c.me.role, peutAppeler = c.espace.appelle) }

private enum class VueCollegues { LISTE, DIRECTE, SALON }

/** Exécute un geste et traduit les erreurs ; `false` : il n'a pas abouti (le message est passé à `surErreur`). */
private suspend fun geste(modele: AppModele, surErreur: (String) -> Unit, bloc: suspend () -> Unit): Boolean =
    try {
        bloc()
        true
    } catch (e: ErreurApi.NonAuthentifie) {
        modele.sessionPerdue()
        false
    } catch (e: ErreurApi.AppliTropAncienne) {
        MiseAJour.exiger(e.message)
        false
    } catch (e: CancellationException) {
        throw e
    } catch (e: ErreurApi.HorsLigne) {
        surErreur(Collegues.MESSAGE_COUPURE)
        false
    } catch (e: Exception) {
        surErreur(e.message ?: "Le geste n'a pas pu être enregistré.")
        false
    }

/**
 * Messagerie entre collègues (personnel seulement) : conversations et salons, fil avec réponses, corrections, retraits et
 * pièces jointes, avis et membres. Le serveur juge chaque geste ; rien n'est gardé hors ligne.
 */
@Composable
fun EcranCollegues(modele: AppModele, moi: String, monRole: String, peutAppeler: Boolean = false) {
    val client = modele.client!!
    var vue by remember { mutableStateOf(VueCollegues.LISTE) }
    var ouverte by remember { mutableStateOf<ColConversation?>(null) }
    var version by remember { mutableIntStateOf(0) }
    val retour: () -> Unit = {
        ouverte = null
        vue = VueCollegues.LISTE
        version++
    }
    BackHandler(enabled = ouverte != null || vue != VueCollegues.LISTE) { retour() }
    val conversation = ouverte
    when {
        conversation != null -> FilCollegues(modele, moi, conversation, peutAppeler, retour)
        vue == VueCollegues.DIRECTE -> NouvelleDirecte(modele, retour) { ouverte = it }
        vue == VueCollegues.SALON -> NouveauSalonCollegues(modele, monRole, retour) { ouverte = it }
        else -> Column(Modifier.verticalScroll(rememberScrollState()), verticalArrangement = Arrangement.spacedBy(8.dp)) {
            Titre("Collègues")
            Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                Button(onClick = { vue = VueCollegues.DIRECTE }, modifier = Modifier.heightIn(min = 48.dp).testTag("col-nouvelle")) { Text("Nouvelle conversation") }
                OutlinedButton(onClick = { vue = VueCollegues.SALON }, modifier = Modifier.heightIn(min = 48.dp).testTag("col-nouveau-salon")) { Text("Nouveau salon") }
            }
            Chargeur("col-liste-$version", modele::sessionPerdue, { Lecture(client.colConversations(), false, System.currentTimeMillis()) }) { liste, recharger ->
                if (liste.isEmpty()) Text("Aucune conversation.")
                liste.forEach { c ->
                    Ligne(
                        c.nom, Collegues.detailConversation(c), Collegues.libelleNonLus(c.nonLus),
                        Modifier.clickable(role = Role.Button) { ouverte = c }.testTag("col-conversation-${c.id}"),
                    )
                    HorizontalDivider()
                }
                TextButton(onClick = recharger, modifier = Modifier.heightIn(min = 48.dp)) { Text("Actualiser") }
            }
        }
    }
}

@Composable
private fun NouvelleDirecte(modele: AppModele, retour: () -> Unit, ouvrir: (ColConversation) -> Unit) {
    val client = modele.client!!
    var saisie by remember { mutableStateOf("") }
    var terme by remember { mutableStateOf("") }
    var envoi by remember { mutableStateOf(false) }
    var erreur by remember { mutableStateOf<String?>(null) }
    val portee = rememberCoroutineScope()
    Column(Modifier.verticalScroll(rememberScrollState()), verticalArrangement = Arrangement.spacedBy(8.dp)) {
        TextButton(onClick = retour, modifier = Modifier.heightIn(min = 48.dp)) { Text("‹ Collègues") }
        Titre("Nouvelle conversation")
        RechercheCollegue(saisie, { saisie = it }) { terme = saisie }
        MessageErreur(erreur)
        Chargeur("col-annuaire-$terme", modele::sessionPerdue, { Lecture(client.colAnnuaire(terme), false, System.currentTimeMillis()) }) { liste, _ ->
            if (liste.isEmpty()) Text("Aucun collègue trouvé.")
            liste.forEach { p ->
                Ligne(
                    p.nom, null,
                    modifier = Modifier.clickable(enabled = !envoi, role = Role.Button) {
                        envoi = true
                        erreur = null
                        portee.launch {
                            geste(modele, { erreur = it }) {
                                ouvrir(modele.cles.executer("collegues-directe:${p.userId}") { k -> client.colOuvrirDirecte(p.userId, k) })
                            }
                            envoi = false
                        }
                    }.testTag("col-personne-${p.userId}"),
                )
                HorizontalDivider()
            }
        }
    }
}

@Composable
private fun RechercheCollegue(saisie: String, changer: (String) -> Unit, chercher: () -> Unit) {
    OutlinedTextField(
        saisie, changer, label = { Text("Nom d'un collègue") }, singleLine = true,
        modifier = Modifier.fillMaxWidth().testTag("col-recherche"),
    )
    OutlinedButton(onClick = chercher, modifier = Modifier.heightIn(min = 48.dp).testTag("col-chercher")) { Text("Chercher") }
}

@Composable
private fun NouveauSalonCollegues(modele: AppModele, monRole: String, retour: () -> Unit, ouvrir: (ColConversation) -> Unit) {
    val client = modele.client!!
    var nom by remember { mutableStateOf("") }
    var description by remember { mutableStateOf("") }
    var visibilite by remember { mutableStateOf("prive") }
    var membres by remember { mutableStateOf(emptyMap<String, ColCollegue>()) }
    var saisie by remember { mutableStateOf("") }
    var terme by remember { mutableStateOf("") }
    var tente by remember { mutableStateOf(false) }
    var envoi by remember { mutableStateOf(false) }
    var erreur by remember { mutableStateOf<String?>(null) }
    val portee = rememberCoroutineScope()
    val erreurSaisie = Collegues.erreurSalon(nom, description)
    Column(Modifier.verticalScroll(rememberScrollState()), verticalArrangement = Arrangement.spacedBy(8.dp)) {
        TextButton(onClick = retour, modifier = Modifier.heightIn(min = 48.dp)) { Text("‹ Collègues") }
        Titre("Nouveau salon")
        OutlinedTextField(nom, { nom = it }, label = { Text("Nom du salon") }, singleLine = true, modifier = Modifier.fillMaxWidth().testTag("col-salon-nom"))
        OutlinedTextField(description, { description = it }, label = { Text("Description (facultative)") }, modifier = Modifier.fillMaxWidth())
        listOf("prive", "tous", "role").forEach { v ->
            FilterChip(selected = visibilite == v, onClick = { visibilite = v }, label = { Text(Collegues.libelleVisibilite(v)) }, modifier = Modifier.heightIn(min = 48.dp))
        }
        Text("Membres" + if (membres.isEmpty()) "" else " : " + membres.values.joinToString(", ") { it.nom }, style = MaterialTheme.typography.titleMedium)
        RechercheCollegue(saisie, { saisie = it }) { terme = saisie }
        Chargeur("col-membres-$terme", modele::sessionPerdue, { Lecture(client.colAnnuaire(terme), false, System.currentTimeMillis()) }) { liste, _ ->
            liste.forEach { p ->
                Row(
                    Modifier.fillMaxWidth().heightIn(min = 48.dp).clickable(role = Role.Checkbox) {
                        membres = if (p.userId in membres) membres - p.userId else membres + (p.userId to p)
                    },
                    verticalAlignment = Alignment.CenterVertically,
                ) {
                    Checkbox(checked = p.userId in membres, onCheckedChange = null)
                    Text(p.nom, Modifier.padding(start = 8.dp))
                }
            }
        }
        if (tente && erreurSaisie != null) Text(erreurSaisie, color = MaterialTheme.colorScheme.error)
        MessageErreur(erreur)
        Button(
            enabled = !envoi,
            modifier = Modifier.fillMaxWidth().heightIn(min = 48.dp).testTag("col-salon-creer"),
            onClick = {
                tente = true
                if (erreurSaisie == null) {
                    envoi = true
                    erreur = null
                    val corps = Collegues.corpsSalon(nom, description, visibilite, monRole, membres.keys)
                    portee.launch {
                        geste(modele, { erreur = it }) {
                            ouvrir(modele.cles.executer("collegues-salon:$corps") { k -> client.colCreerSalon(corps, k) })
                        }
                        envoi = false
                    }
                }
            },
        ) { Text("Créer le salon") }
    }
}

/** Pièce choisie, en mémoire jusqu'à l'envoi ; jamais écrite sur disque. */
private class PieceChoisie(val nom: String, val mime: String, val octets: ByteArray)

private fun nomDe(contexte: Context, uri: Uri): String? =
    contexte.contentResolver.query(uri, arrayOf(OpenableColumns.DISPLAY_NAME), null, null, null)?.use {
        if (it.moveToFirst()) it.getString(0) else null
    }

/** Une photo est redressée et réduite (position GPS retirée) ; un document part tel quel, 20 Mo au plus. */
private fun preparerPiece(contexte: Context, uri: Uri): Pair<PieceChoisie?, String?> = try {
    val mime = contexte.contentResolver.getType(uri) ?: "application/octet-stream"
    val nom = nomDe(contexte, uri) ?: "fichier"
    if (mime == "image/jpeg" || mime == "image/png" || mime == "image/webp") {
        val p = PhotoJustificatif.preparer(contexte.contentResolver, uri, System.currentTimeMillis().toString())
        if (p == null) null to Collegues.PIECE_ILLISIBLE
        else PieceChoisie(nom.substringBeforeLast('.').ifBlank { "photo" } + ".jpg", "image/jpeg", p.octets) to null
    } else {
        val sortie = ByteArrayOutputStream()
        contexte.contentResolver.openInputStream(uri)!!.use { entree ->
            val tampon = ByteArray(64 * 1024)
            while (sortie.size() <= Collegues.PIECE_MAX_OCTETS) {
                val n = entree.read(tampon)
                if (n < 0) break
                sortie.write(tampon, 0, n)
            }
        }
        when {
            sortie.size() == 0 -> null to Collegues.PIECE_ILLISIBLE
            sortie.size() > Collegues.PIECE_MAX_OCTETS -> null to Collegues.PIECE_TROP_LOURDE
            else -> PieceChoisie(nom, mime, sortie.toByteArray()) to null
        }
    }
} catch (e: Exception) {
    null to Collegues.PIECE_ILLISIBLE
}

@Composable
private fun FilCollegues(modele: AppModele, moi: String, conversation: ColConversation, peutAppeler: Boolean, retour: () -> Unit) {
    val client = modele.client!!
    val contexte = LocalContext.current
    val cycle = LocalLifecycleOwner.current
    val portee = rememberCoroutineScope()
    var messages by remember { mutableStateOf<List<ColMessage>?>(null) }
    var encoreAvant by remember { mutableStateOf(false) }
    var dernierLu by remember { mutableStateOf<String?>(null) }
    var releve by remember { mutableIntStateOf(0) }
    var erreurLecture by remember { mutableStateOf<String?>(null) }
    var erreur by remember { mutableStateOf<String?>(null) }
    var texte by remember { mutableStateOf("") }
    var reponseA by remember { mutableStateOf<ColMessage?>(null) }
    var correction by remember { mutableStateOf<ColMessage?>(null) }
    var piece by remember { mutableStateOf<PieceChoisie?>(null) }
    var confirmer by remember { mutableStateOf(false) }
    // Message déjà envoyé dont la pièce reste à joindre.
    var sansPiece by remember { mutableStateOf<String?>(null) }
    var aRetirer by remember { mutableStateOf<ColMessage?>(null) }
    var envoi by remember { mutableStateOf(false) }
    var membres by remember { mutableStateOf(false) }
    var aVoir by remember { mutableStateOf<ColPiece?>(null) }
    val defilement = rememberLazyListState()
    var demanderAppel by remember { mutableStateOf(false) }
    var appel by remember { mutableStateOf(false) }

    if (appel) {
        SalleSeance(modele, SourceVisio.Appeler(conversation.id)) { appel = false }
        return
    }

    fun choisie(uri: Uri?) {
        if (uri == null) return
        sansPiece = null
        portee.launch {
            val (p, probleme) = withContext(Dispatchers.IO) { preparerPiece(contexte, uri) }
            piece = p
            erreur = probleme
        }
    }
    val photo = rememberLauncherForActivityResult(ActivityResultContracts.PickVisualMedia()) { choisie(it) }
    val document = rememberLauncherForActivityResult(ActivityResultContracts.OpenDocument()) { choisie(it) }

    // Relecture tant que le fil est affiché au premier plan ; marque lu jusqu'au dernier message reçu.
    LaunchedEffect(conversation.id, releve) {
        cycle.lifecycle.repeatOnLifecycle(Lifecycle.State.RESUMED) {
            while (true) {
                geste(modele, { erreurLecture = it }) {
                    val recents = client.colMessages(conversation.id)
                    val avant = messages
                    if (avant == null) encoreAvant = recents.size >= Collegues.PAGE
                    messages = Collegues.fusionner(avant.orEmpty(), recents)
                    erreurLecture = null
                    val dernier = recents.lastOrNull()?.id
                    if (dernier != null && dernier != dernierLu) {
                        client.colMarquerLu(conversation.id, dernier)
                        dernierLu = dernier
                    }
                }
                delay(Collegues.RAFRAICHIR_MS)
            }
        }
    }
    val dernierId = messages?.lastOrNull()?.id
    LaunchedEffect(dernierId) {
        val n = defilement.layoutInfo.totalItemsCount
        if (dernierId != null && n > 0) defilement.scrollToItem(n - 1)
    }

    val erreurSaisie = Collegues.erreurMessage(texte, piece != null)

    fun envoyer() {
        envoi = true
        erreur = null
        val corps = texte.trim()
        val reponse = reponseA?.id
        val jointe = piece
        portee.launch {
            geste(modele, { erreur = if (sansPiece != null) "Le message est envoyé, mais la pièce n'est pas jointe : $it" else it }) {
                // La clé sert aussi d'identifiant de message : même envoi, même message, même après une coupure.
                val id = sansPiece ?: modele.cles.executer(Collegues.intentionEnvoi(conversation.id, corps, reponse, jointe?.let { "${it.nom}:${it.octets.size}" })) { k ->
                    client.colEcrire(conversation.id, ColNouveauMessage(k, corps, reponse, jointe != null), k)
                    k
                }
                if (jointe != null) {
                    // Le message est créé : un nouvel essai n'enverra plus que la pièce.
                    sansPiece = id
                    texte = ""
                    reponseA = null
                    val b = withContext(Dispatchers.Default) { Base64.getEncoder().encodeToString(jointe.octets) }
                    modele.cles.executer("collegues-piece:$id:${jointe.nom}:${jointe.octets.size}") { k -> client.colJoindre(id, ColPieceBody(jointe.nom, jointe.mime, b), k) }
                }
                texte = ""
                reponseA = null
                piece = null
                sansPiece = null
                releve++
            }
            envoi = false
        }
    }

    Column(Modifier.fillMaxSize(), verticalArrangement = Arrangement.spacedBy(4.dp)) {
        Row(Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.SpaceBetween) {
            TextButton(onClick = retour, modifier = Modifier.heightIn(min = 48.dp)) { Text("‹ Collègues") }
            if (peutAppeler) TextButton(onClick = { demanderAppel = true }, modifier = Modifier.heightIn(min = 48.dp).testTag("col-appeler")) { Text("Appeler") }
            TextButton(onClick = { membres = true }, modifier = Modifier.heightIn(min = 48.dp).testTag("col-membres")) { Text("Membres et avis") }
        }
        Titre(conversation.nom)
        MessageErreur(erreurLecture)
        LazyColumn(Modifier.weight(1f).fillMaxWidth(), state = defilement, verticalArrangement = Arrangement.spacedBy(8.dp)) {
            val liste = messages
            if (liste == null) {
                item { Text("Chargement…") }
            } else {
                if (encoreAvant) item {
                    TextButton(modifier = Modifier.heightIn(min = 48.dp), onClick = {
                        portee.launch {
                            geste(modele, { erreur = it }) {
                                val anciens = client.colMessages(conversation.id, avant = liste.first().id)
                                encoreAvant = anciens.size >= Collegues.PAGE
                                messages = anciens + messages.orEmpty()
                            }
                        }
                    }) { Text("Messages précédents") }
                }
                if (liste.isEmpty()) item { Text("Aucun message.") }
                items(liste, key = { it.id }) { m ->
                    BulleCollegue(
                        m, liste.firstOrNull { it.id == m.reponseA },
                        repondre = { correction = null; reponseA = m },
                        corriger = { reponseA = null; piece = null; correction = m; texte = m.corps },
                        retirer = { aRetirer = m },
                        voir = { aVoir = it },
                    )
                }
            }
        }
        val c = correction
        val r = reponseA
        if (c != null) Row(verticalAlignment = Alignment.CenterVertically) {
            Text("Correction d'un message", Modifier.weight(1f))
            TextButton(onClick = { correction = null; texte = "" }) { Text("Annuler") }
        }
        if (r != null) Row(verticalAlignment = Alignment.CenterVertically) {
            Text("Réponse à ${r.auteurNom} : ${Collegues.citation(r)}", Modifier.weight(1f), maxLines = 1)
            TextButton(onClick = { reponseA = null }) { Text("Annuler") }
        }
        piece?.let { p ->
            Row(verticalAlignment = Alignment.CenterVertically) {
                Text("${p.nom} (${Collegues.libelleTaille(p.octets.size.toLong())})", Modifier.weight(1f), maxLines = 1)
                TextButton(enabled = !envoi, onClick = { piece = null; sansPiece = null; releve++ }) { Text("Retirer la pièce") }
            }
        }
        MessageErreur(erreur)
        OutlinedTextField(
            texte, { texte = it }, label = { Text("Message") }, maxLines = 4,
            modifier = Modifier.fillMaxWidth().testTag("col-texte"),
        )
        Row(Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.spacedBy(4.dp)) {
            if (c == null) {
                TextButton(enabled = !envoi, modifier = Modifier.heightIn(min = 48.dp), onClick = { photo.launch(PickVisualMediaRequest(ActivityResultContracts.PickVisualMedia.ImageOnly)) }) { Text("Photo") }
                TextButton(enabled = !envoi, modifier = Modifier.heightIn(min = 48.dp), onClick = { document.launch(Collegues.TYPES_DOCUMENTS.toTypedArray()) }) { Text("Document") }
            }
            Button(
                enabled = !envoi && erreurSaisie == null,
                modifier = Modifier.weight(1f).heightIn(min = 48.dp).testTag("col-envoyer"),
                onClick = {
                    if (c == null) {
                        confirmer = true
                    } else {
                        envoi = true
                        erreur = null
                        val corps = texte
                        portee.launch {
                            geste(modele, { erreur = it }) {
                                client.colCorriger(c.id, corps)
                                correction = null
                                texte = ""
                                messages = messages?.map { if (it.id == c.id) it.copy(corps = corps.trim()) else it }
                                releve++
                            }
                            envoi = false
                        }
                    }
                },
            ) { Text(if (c == null) "Envoyer" else "Enregistrer") }
        }
    }

    if (demanderAppel) AlertDialog(
        properties = DIALOGUE_SECURISE,
        onDismissRequest = { demanderAppel = false },
        title = { Text("Appeler en visio ?") },
        text = { Text("Les membres de « ${conversation.nom} » seront sonnés.") },
        confirmButton = { TextButton(onClick = { demanderAppel = false; appel = true }) { Text("Appeler") } },
        dismissButton = { TextButton(onClick = { demanderAppel = false }) { Text("Annuler") } },
    )
    if (confirmer) AlertDialog(
        properties = DIALOGUE_SECURISE,
        onDismissRequest = { confirmer = false },
        title = { Text("Envoyer ce message ?") },
        text = { Text("À : ${conversation.nom}") },
        confirmButton = { TextButton(modifier = Modifier.testTag("col-confirmer"), onClick = { confirmer = false; envoyer() }) { Text("Envoyer") } },
        dismissButton = { TextButton(onClick = { confirmer = false }) { Text("Annuler") } },
    )
    aRetirer?.let { m ->
        AlertDialog(
            properties = DIALOGUE_SECURISE,
            onDismissRequest = { aRetirer = null },
            title = { Text("Retirer ce message ?") },
            text = { Text("Il ne sera plus visible des membres.") },
            confirmButton = {
                TextButton(onClick = {
                    aRetirer = null
                    portee.launch {
                        geste(modele, { erreur = it }) {
                            client.colRetirer(m.id)
                            messages = messages?.map { if (it.id == m.id) it.copy(retire = true, corps = "", pieces = emptyList()) else it }
                            releve++
                        }
                    }
                }) { Text("Retirer") }
            },
            dismissButton = { TextButton(onClick = { aRetirer = null }) { Text("Annuler") } },
        )
    }
    if (membres) MembresCollegues(modele, moi, conversation, fermer = { membres = false }, quitte = { membres = false; retour() })
    aVoir?.let { p -> VoirPiece(modele, p) { aVoir = null } }
}

@Composable
private fun BulleCollegue(
    m: ColMessage,
    cite: ColMessage?,
    repondre: () -> Unit,
    corriger: () -> Unit,
    retirer: () -> Unit,
    voir: (ColPiece) -> Unit,
) {
    Card(Modifier.fillMaxWidth().testTag("col-message-${m.id}")) {
        Column(Modifier.padding(12.dp), verticalArrangement = Arrangement.spacedBy(2.dp)) {
            val entete = (if (m.deMoi) "Moi" else m.auteurNom) + " · " + Collegues.quand(m.creeLe) +
                if (m.modifieLe != null && !m.retire) " · corrigé" else ""
            Text(entete, style = MaterialTheme.typography.labelMedium, color = MaterialTheme.colorScheme.onSurfaceVariant)
            if (m.reponseA != null) {
                Text(
                    "↪ " + (cite?.let { "${it.auteurNom} : ${Collegues.citation(it)}" } ?: "Réponse à un message précédent"),
                    style = MaterialTheme.typography.bodySmall, maxLines = 1,
                )
            }
            if (m.retire) {
                Text("Message retiré", color = MaterialTheme.colorScheme.onSurfaceVariant)
                return@Column
            }
            if (m.corps.isNotBlank()) Text(m.corps)
            m.pieces.forEach { p ->
                val etat = Collegues.libelleEtatPiece(p.etat)
                if (etat == null) {
                    TextButton(onClick = { voir(p) }, modifier = Modifier.heightIn(min = 48.dp)) { Text("${p.nom} (${Collegues.libelleTaille(p.taille)})") }
                } else {
                    Text("${p.nom} : $etat", style = MaterialTheme.typography.bodyMedium)
                }
            }
            Row {
                TextButton(onClick = repondre, modifier = Modifier.heightIn(min = 48.dp)) { Text("Répondre") }
                if (m.deMoi) {
                    TextButton(onClick = corriger, modifier = Modifier.heightIn(min = 48.dp)) { Text("Corriger") }
                    TextButton(onClick = retirer, modifier = Modifier.heightIn(min = 48.dp)) { Text("Retirer") }
                }
            }
        }
    }
}

@Composable
private fun MembresCollegues(modele: AppModele, moi: String, conversation: ColConversation, fermer: () -> Unit, quitte: () -> Unit) {
    val client = modele.client!!
    val portee = rememberCoroutineScope()
    var version by remember { mutableIntStateOf(0) }
    var erreur by remember { mutableStateOf<String?>(null) }
    var confirmerDepart by remember { mutableStateOf(false) }
    AlertDialog(
        properties = DIALOGUE_SECURISE,
        onDismissRequest = fermer,
        title = { Text("Membres et avis") },
        text = {
            Column(Modifier.verticalScroll(rememberScrollState()), verticalArrangement = Arrangement.spacedBy(4.dp)) {
                MessageErreur(erreur)
                Chargeur("col-detail-${conversation.id}-$version", modele::sessionPerdue, {
                    Lecture(client.colDetail(conversation.id), false, System.currentTimeMillis())
                }) { d: ColDetail, _ ->
                    Text("Me prévenir des nouveaux messages")
                    Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                        listOf("tout" to "Tous", "rien" to "Aucun").forEach { (code, libelle) ->
                            FilterChip(
                                selected = d.conversation.avis == code,
                                onClick = {
                                    erreur = null
                                    portee.launch { geste(modele, { erreur = it }) { client.colReglerAvis(conversation.id, code); version++ } }
                                },
                                label = { Text(libelle) },
                                modifier = Modifier.heightIn(min = 48.dp).testTag("col-avis-$code"),
                            )
                        }
                    }
                    d.membres.forEach { Ligne(it.nom, if (it.gerant && d.conversation.nature == "salon") "Gérant" else null) }
                    if (d.conversation.nature == "salon" && d.conversation.membre) {
                        if (confirmerDepart) {
                            Text("Quitter ce salon ?")
                            Button(
                                onClick = {
                                    erreur = null
                                    portee.launch { geste(modele, { erreur = it }) { client.colRetirerMembre(conversation.id, moi); quitte() } }
                                },
                                modifier = Modifier.heightIn(min = 48.dp).testTag("col-quitter-confirmer"),
                            ) { Text("Confirmer") }
                        } else {
                            OutlinedButton(onClick = { confirmerDepart = true }, modifier = Modifier.heightIn(min = 48.dp).testTag("col-quitter")) { Text("Quitter le salon") }
                        }
                    }
                }
            }
        },
        confirmButton = { TextButton(onClick = fermer) { Text("Fermer") } },
    )
}

private sealed interface Apercu {
    data object Chargement : Apercu
    data class Images(val pages: List<Bitmap>) : Apercu
    data class Texte(val texte: String) : Apercu
    data class Echec(val message: String) : Apercu
}

/** Grand côté borné au décodage, pour ne pas saturer la mémoire. */
private fun image(octets: ByteArray): Bitmap? {
    val bornes = BitmapFactory.Options().apply { inJustDecodeBounds = true }
    BitmapFactory.decodeByteArray(octets, 0, octets.size, bornes)
    var echantillon = 1
    while (maxOf(bornes.outWidth, bornes.outHeight) / echantillon > 2048) echantillon *= 2
    return BitmapFactory.decodeByteArray(octets, 0, octets.size, BitmapFactory.Options().apply { inSampleSize = echantillon })
}

/** Affichage dans l'appli (photo, PDF, texte) : ni partage ni copie durable. */
@Composable
private fun VoirPiece(modele: AppModele, piece: ColPiece, fermer: () -> Unit) {
    val client = modele.client!!
    val contexte = LocalContext.current
    var apercu by remember { mutableStateOf<Apercu>(Apercu.Chargement) }
    val affichable = piece.mime.startsWith("image/") || piece.mime == "application/pdf" || piece.mime.startsWith("text/plain")
    LaunchedEffect(piece.id) {
        if (!affichable) {
            apercu = Apercu.Echec(Collegues.PIECE_NON_AFFICHABLE)
            return@LaunchedEffect
        }
        geste(modele, { apercu = Apercu.Echec(it) }) {
            val octets = client.colTelecharger(piece.id)
            apercu = withContext(Dispatchers.IO) {
                when {
                    piece.mime == "application/pdf" -> Apercu.Images(rendre(contexte, octets, contexte.resources.displayMetrics.widthPixels))
                    piece.mime.startsWith("image/") -> image(octets)?.let { Apercu.Images(listOf(it)) } ?: Apercu.Echec(Collegues.PIECE_ILLISIBLE)
                    else -> Apercu.Texte(String(octets, Charsets.UTF_8).take(20_000))
                }
            }
        }
    }
    AlertDialog(
        properties = DIALOGUE_SECURISE,
        onDismissRequest = fermer,
        title = { Text(piece.nom) },
        text = {
            Column(Modifier.verticalScroll(rememberScrollState()), verticalArrangement = Arrangement.spacedBy(8.dp)) {
                when (val a = apercu) {
                    Apercu.Chargement -> Text("Ouverture…")
                    is Apercu.Echec -> MessageErreur(a.message)
                    is Apercu.Texte -> Text(a.texte)
                    is Apercu.Images -> a.pages.forEachIndexed { i, p ->
                        Image(
                            p.asImageBitmap(), contentDescription = null, contentScale = ContentScale.FillWidth,
                            modifier = Modifier.fillMaxWidth().semantics { contentDescription = "Page ${i + 1} sur ${a.pages.size}" },
                        )
                    }
                }
            }
        },
        confirmButton = { TextButton(onClick = fermer) { Text("Fermer") } },
    )
}
