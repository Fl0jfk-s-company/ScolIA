package fr.scolia.mobile.app.ecrans

import androidx.compose.material3.Switch
import fr.scolia.mobile.app.ui.DIALOGUE_SECURISE
import androidx.activity.compose.BackHandler
import androidx.compose.foundation.clickable
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.Button
import androidx.compose.material3.Card
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.LocalTextStyle
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.ui.platform.LocalLayoutDirection
import androidx.compose.ui.unit.LayoutDirection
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
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.text.input.KeyboardType
import androidx.compose.ui.text.input.PasswordVisualTransformation
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.unit.dp
import fr.scolia.mobile.app.AppModele
import fr.scolia.mobile.app.ui.Chargeur
import fr.scolia.mobile.app.ui.Ligne
import fr.scolia.mobile.app.ui.MessageErreur
import fr.scolia.mobile.app.ui.Titre
import fr.scolia.mobile.app.ui.dateFr
import fr.scolia.mobile.core.Chemins
import fr.scolia.mobile.core.ContexteFil
import fr.scolia.mobile.core.contexteConversation
import fr.scolia.mobile.core.libelleCarte
import fr.scolia.mobile.core.phraseAbsence
import fr.scolia.mobile.core.ErreurApi
import fr.scolia.mobile.core.EtatConnexion
import fr.scolia.mobile.core.Lecture
import fr.scolia.mobile.core.MessagerieGestes
import fr.scolia.mobile.core.Profil
import fr.scolia.mobile.core.Message
import fr.scolia.mobile.core.Traduction
import fr.scolia.mobile.core.Traductions
import fr.scolia.mobile.core.signalerTraduction
import fr.scolia.mobile.core.traduireMessage
import fr.scolia.mobile.core.CarteDocument
import fr.scolia.mobile.core.cartesDocument
import kotlinx.coroutines.launch
import android.graphics.Bitmap
import android.graphics.BitmapFactory
import androidx.compose.foundation.Image
import androidx.compose.foundation.selection.selectable
import androidx.compose.material3.RadioButton
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.ui.Alignment
import androidx.compose.ui.graphics.asImageBitmap
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.semantics.LiveRegionMode
import androidx.compose.ui.semantics.liveRegion
import fr.scolia.mobile.core.EcrireFamille
import fr.scolia.mobile.core.EnfantFamille
import fr.scolia.mobile.core.GenrePiece
import fr.scolia.mobile.core.MessagerieFamille
import fr.scolia.mobile.core.MsgPiece
import fr.scolia.mobile.core.PhotoFacture
import fr.scolia.mobile.core.PiecesMessage
import fr.scolia.mobile.core.ecrireALaFamille
import fr.scolia.mobile.core.enfantsMessagerie
import fr.scolia.mobile.core.octetsPieceMessage
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.withContext

// ---------- Messagerie ----------

@Composable
fun EcranMessagerie(modele: AppModele, profil: Profil, eleveId: String?) {
    var ecrit by rememberSaveable { mutableStateOf(false) }
    var mots by rememberSaveable { mutableStateOf(false) }
    var envoye by rememberSaveable { mutableStateOf<String?>(null) }
    var filOuvert by rememberSaveable { mutableStateOf<String?>(null) }
    val f = filOuvert
    if (f != null) {
        BackHandler { filOuvert = null }
        EcranFil(modele, f) { filOuvert = null }
        return
    }
    if (mots) {
        BackHandler { mots = false }
        EcranMotsASigner(modele, profil) { mots = false }
        return
    }
    if (ecrit) {
        BackHandler { ecrit = false }
        EcranNouveauMessage(modele, profil, eleveId, retour = { ecrit = false }, envoi = { ecrit = false; envoye = it })
        return
    }
    BandeauCharteMobile(modele)
    BandeauRestrictionMobile(modele)
    Chargeur("fils", modele::sessionPerdue, { modele.lecteur!!.lire(Chemins.FILS, Chemins.listeFils) }) { fils, relire ->
        SuivreFluxMessages(modele, null, relire)
        envoye?.let { Text(it, Modifier.semantics { liveRegion = LiveRegionMode.Polite }.testTag("message-envoye")) }
        if (MessagerieFamille.peutEcrire(profil)) {
            Button(onClick = { envoye = null; ecrit = true }, modifier = Modifier.heightIn(min = 48.dp).testTag("nouveau-message")) { Text("Nouveau message") }
        } else {
            Text("Pour écrire à une famille, utilisez « Écrire à une famille » ou le web.", style = MaterialTheme.typography.bodySmall)
        }
        if (profil != Profil.PERSONNEL) {
            OutlinedButton(onClick = { mots = true }, modifier = Modifier.heightIn(min = 48.dp).testTag("mots-a-signer")) { Text("Mots à signer") }
        }
        if (fils.isEmpty()) Text("Aucun message.")
        LazyColumn {
            items(fils.sortedByDescending { it.lastMessageAt }, key = { it.id }) { fil ->
                val nonLus = if (fil.nbNonLus > 0) "${fil.nbNonLus} non lu(s)" else null
                Ligne(
                    fil.sujet,
                    listOfNotNull(fil.eleveLabel, dateFr(fil.lastMessageAt)).joinToString(" · "),
                    nonLus,
                    Modifier.clickable(role = Role.Button) { filOuvert = fil.id }.semantics {
                        contentDescription = "${fil.sujet}${nonLus?.let { ", $it" } ?: ""}"
                    },
                )
                HorizontalDivider()
            }
        }
    }
}

@Composable
private fun EcranFil(modele: AppModele, filId: String, retour: () -> Unit) {
    val client = modele.client!!
    var reponse by remember(filId) { mutableStateOf(modele.brouillonMessage(filId)) }
    LaunchedEffect(filId, reponse) { modele.garderBrouillonMessage(filId, reponse) }
    var document by remember { mutableStateOf<CarteDocument?>(null) }
    document?.let { c ->
        DocumentJoint(modele, c) { document = null }
        return
    }
    var confirmer by remember { mutableStateOf(false) }
    var envoi by remember { mutableStateOf(false) }
    var erreur by remember { mutableStateOf<String?>(null) }
    val portee = rememberCoroutineScope()
    var piece by remember { mutableStateOf<MsgPiece?>(null) }
    piece?.let { p ->
        BackHandler { piece = null }
        VisionneusePiece(modele, p) { piece = null }
        return
    }
    OutlinedButton(onClick = retour, modifier = Modifier.heightIn(min = 48.dp)) { Text("Retour aux messages") }
    Chargeur(filId, modele::sessionPerdue, { Lecture(client.fil(filId), false, System.currentTimeMillis()) }) { d, recharger ->
        Titre(d.fil.sujet)
        SuivreFluxMessages(modele, filId, recharger)
        var cartes by remember(filId) { mutableStateOf<List<CarteDocument>>(emptyList()) }
        LaunchedEffect(d.messages) {
            try {
                cartes = client.cartesDocument(filId)
            } catch (e: kotlinx.coroutines.CancellationException) {
                throw e
            } catch (_: Exception) {
            }
        }
        // Traductions demandées depuis cet écran : elles priment sur celles lues avec le fil.
        var traductions by remember(filId) { mutableStateOf(mapOf<String, Traduction>()) }
        var demandes by remember(filId) { mutableStateOf(setOf<String>()) }
        val demandees = remember(filId) { mutableSetOf<String>() }
        fun appeler(action: suspend () -> Unit) {
            portee.launch {
                try {
                    action()
                } catch (e: ErreurApi.NonAuthentifie) {
                    modele.sessionPerdue()
                } catch (e: kotlinx.coroutines.CancellationException) {
                    throw e
                } catch (e: Exception) {
                    erreur = e.message
                }
            }
        }
        fun traduire(id: String) {
            demandees.add(id)
            demandes = demandes + id
            appeler {
                try {
                    traductions = traductions + (id to client.traduireMessage(filId, id))
                } finally {
                    demandes = demandes - id
                }
            }
        }
        LaunchedEffect(d.messages) { Traductions.aDemander(d.messages, demandees).forEach(::traduire) }
        // Raccourcis joints et réponse d'absence : un échec laisse la conversation lisible.
        var contexte by remember(filId) { mutableStateOf(ContexteFil()) }
        LaunchedEffect(d.messages) {
            try {
                contexte = client.contexteConversation(filId)
            } catch (e: kotlinx.coroutines.CancellationException) {
                throw e
            } catch (_: Exception) {
            }
        }
        contexte.absents.forEach { Text(phraseAbsence(it), style = MaterialTheme.typography.bodySmall) }
        LazyColumn(Modifier.fillMaxWidth().heightIn(max = 480.dp)) {
            items(d.messages, key = { it.id }) { m ->
                Card(Modifier.fillMaxWidth().padding(vertical = 4.dp)) {
                    Column(Modifier.padding(12.dp)) {
                        Text("${m.auteurLabel ?: "—"} · ${dateFr(m.createdAt)}", style = MaterialTheme.typography.labelLarge)
                        CorpsTraduit(
                            m,
                            traductions[m.id] ?: m.traduction,
                            enDemande = m.id in demandes,
                            traduire = { traduire(m.id) },
                            signaler = { appeler { client.signalerTraduction(filId, m.id) } },
                        )
                        val moi = (modele.etat as? EtatConnexion.Connecte)?.me?.userId
                        contexte.cartes.filter { it.messageId == m.id }.mapNotNull { libelleCarte(it.nature) }
                            .forEach { Text("À faire : $it", style = MaterialTheme.typography.labelMedium) }
                        if (moi != null && MessagerieGestes.peutGerer(m.auteurUserId, m.corps, moi)) {
                            GestesMessageMobile(modele, m.id, m.corps, recharger)
                        }
                        if (moi != null && m.auteurUserId != moi) {
                            SignalerMessageMobile(modele, filId, m.id, recharger)
                        }
                        cartes.filter { it.messageId == m.id }.forEach { c ->
                            if (c.lisible) {
                                TextButton(onClick = { document = c }, modifier = Modifier.heightIn(min = 48.dp).testTag("document-${c.id}")) {
                                    Text("Ouvrir ${c.titre ?: "le document"}")
                                }
                            } else {
                                Text("Document non disponible", style = MaterialTheme.typography.bodySmall)
                            }
                        }
                        m.pieces.forEach { p ->
                            TextButton(onClick = { piece = p }, modifier = Modifier.heightIn(min = 48.dp).testTag("piece-${p.id}")) {
                                Text("Ouvrir ${PiecesMessage.libelle(p)}")
                            }
                        }
                    }
                }
            }
        }
        SuiviConversationMobile(modele, filId, d.messages.size, recharger)
        GestesConversationMobile(modele, filId, recharger)
        if (d.peutRepondre == false) {
            Text(MessagerieGestes.FIL_FERME)
        } else {
            d.langueFamille?.let {
                Text("Cette famille lit en ${Traductions.nom(it)} : faites des phrases courtes.", style = MaterialTheme.typography.bodySmall)
            }
            OutlinedTextField(reponse, { reponse = it.take(5000) }, label = { Text("Répondre") }, minLines = 2, modifier = Modifier.fillMaxWidth())
            BoutonDictee { dicte -> reponse = fr.scolia.mobile.core.Dictee.ajouter(reponse, dicte, 5000) }
            MessageErreur(erreur)
            Button(onClick = { confirmer = true }, enabled = reponse.isNotBlank() && !envoi, modifier = Modifier.heightIn(min = 48.dp)) { Text("Envoyer") }
        }
        if (confirmer) {
            // Envoi de message : confirmation humaine (CLAUDE.md).
            AlertDialog(properties = DIALOGUE_SECURISE, 
                onDismissRequest = { confirmer = false },
                title = { Text("Envoyer ce message ?") },
                text = { Text(reponse.take(300)) },
                confirmButton = {
                    TextButton(onClick = {
                        confirmer = false
                        envoi = true // pas de double envoi
                        portee.launch {
                            erreur = null
                            try {
                                val texte = reponse.trim()
                                modele.cles.executer("repondre:$filId:$texte") { k -> client.repondre(filId, texte, k) }
                                reponse = ""
                                recharger()
                            } catch (e: ErreurApi.NonAuthentifie) {
                                modele.sessionPerdue()
                            } catch (e: kotlinx.coroutines.CancellationException) {
                                throw e
                            } catch (e: Exception) {
                                erreur = e.message
                            } finally {
                                envoi = false
                            }
                        }
                    }) { Text("Envoyer") }
                },
                dismissButton = { TextButton(onClick = { confirmer = false }) { Text("Annuler") } },
            )
        }
    }
}

/** Corps d'un message : la traduction d'abord, l'original à un toucher et jamais perdu. */
@Composable
private fun CorpsTraduit(m: Message, t: Traduction?, enDemande: Boolean, traduire: () -> Unit, signaler: () -> Unit) {
    if (t == null || t.etat == "inutile") {
        Text(m.corps)
        return
    }
    var original by rememberSaveable(m.id) { mutableStateOf(false) }
    var signalee by rememberSaveable(m.id) { mutableStateOf(false) }
    val l = Traductions.libelles(t.langue)
    val sens = if (Traductions.droiteAGauche(t.langue)) LayoutDirection.Rtl else LayoutDirection.Ltr
    /** Texte dans la langue du lecteur, aligné et orienté comme elle. */
    @Composable
    fun dansSaLangue(texte: String, petit: Boolean = false) {
        CompositionLocalProvider(LocalLayoutDirection provides sens) {
            Text(texte, Modifier.fillMaxWidth(), style = if (petit) MaterialTheme.typography.bodySmall else LocalTextStyle.current)
        }
    }
    val texte = t.texte
    when {
        t.etat == "traduite" && texte != null -> {
            if (original) Text(m.corps) else dansSaLangue(texte)
            dansSaLangue(Traductions.mention(t.langue), petit = true)
            TextButton(onClick = { original = !original }, modifier = Modifier.heightIn(min = 48.dp).testTag("traduction-original-${m.id}")) {
                Text(if (original) l.voirTraduction else l.voirOriginal)
            }
            TextButton(enabled = !signalee, onClick = { signalee = true; signaler() }, modifier = Modifier.heightIn(min = 48.dp).testTag("traduction-signaler-${m.id}")) {
                Text(l.signaler)
            }
        }
        t.etat == "refusee" -> {
            Text(m.corps)
            dansSaLangue(Traductions.phraseNonTraduit(t), petit = true)
        }
        else -> {
            Text(m.corps)
            if (enDemande || t.etat == "en_cours") {
                Text(l.enCours, Modifier.semantics { liveRegion = LiveRegionMode.Polite }, style = MaterialTheme.typography.bodySmall)
            } else {
                TextButton(onClick = traduire, modifier = Modifier.heightIn(min = 48.dp).testTag("traduction-demander-${m.id}")) { Text(l.traduire) }
            }
        }
    }
}

// ---------- Nouveau message (famille et élève) ----------

@Composable
private fun EcranNouveauMessage(
    modele: AppModele,
    profil: Profil,
    eleveId: String?,
    retour: () -> Unit,
    envoi: (String) -> Unit,
) {
    val client = modele.client!!
    var enfant by remember { mutableStateOf<EnfantFamille?>(null) }
    var sujet by rememberSaveable { mutableStateOf("") }
    var corps by rememberSaveable { mutableStateOf("") }
    var confirmer by remember { mutableStateOf(false) }
    var enCours by remember { mutableStateOf(false) }
    var erreur by remember { mutableStateOf<String?>(null) }
    val portee = rememberCoroutineScope()
    val concerne = if (profil == Profil.ELEVE) eleveId else enfant?.id

    Column(Modifier.verticalScroll(rememberScrollState()), verticalArrangement = Arrangement.spacedBy(8.dp)) {
        OutlinedButton(onClick = retour, modifier = Modifier.heightIn(min = 48.dp)) { Text("Retour aux messages") }
        Titre("Nouveau message")
        if (profil == Profil.ELEVE) {
            if (eleveId == null) Text(MessagerieFamille.SANS_ELEVE) else Text("Ce message concerne : vous.")
        } else {
            Chargeur("enfants-messagerie", modele::sessionPerdue, {
                Lecture(client.enfantsMessagerie(), false, System.currentTimeMillis())
            }) { enfants, _ ->
                if (enfants.isEmpty()) Text(MessagerieFamille.SANS_ENFANT)
                if (enfants.size == 1) {
                    LaunchedEffect(enfants[0].id) { enfant = enfants[0] }
                    Text("Ce message concerne : ${enfants[0].nomComplet}.")
                } else {
                    enfants.forEach { e ->
                        Row(
                            Modifier.fillMaxWidth().heightIn(min = 48.dp)
                                .selectable(selected = enfant?.id == e.id, role = Role.RadioButton) { enfant = e },
                            verticalAlignment = Alignment.CenterVertically,
                        ) {
                            RadioButton(selected = enfant?.id == e.id, onClick = null)
                            Text(e.nomComplet, Modifier.padding(start = 8.dp))
                        }
                    }
                }
            }
        }
        Text("Destinataires : ${MessagerieFamille.DESTINATAIRES}", style = MaterialTheme.typography.bodySmall)
        OutlinedTextField(sujet, { sujet = it.take(EcrireFamille.MAX_SUJET) }, label = { Text("Objet") }, singleLine = true, modifier = Modifier.fillMaxWidth().testTag("message-objet"))
        OutlinedTextField(corps, { corps = it.take(EcrireFamille.MAX_MESSAGE) }, label = { Text("Message") }, minLines = 4, modifier = Modifier.fillMaxWidth().testTag("message-corps"))
        MessageErreur(erreur)
        Button(
            onClick = {
                erreur = EcrireFamille.erreur(sujet, corps)
                if (erreur == null) confirmer = true
            },
            enabled = concerne != null && !enCours,
            modifier = Modifier.heightIn(min = 48.dp).testTag("message-relire"),
        ) { Text("Relire et envoyer") }
    }
    if (confirmer && concerne != null) {
        AlertDialog(
            properties = DIALOGUE_SECURISE,
            onDismissRequest = { confirmer = false },
            title = { Text("Envoyer ce message ?") },
            text = { Text("${EcrireFamille.net(sujet)}\n\n${EcrireFamille.net(corps).take(300)}") },
            confirmButton = {
                TextButton(onClick = {
                    confirmer = false
                    enCours = true // pas de double envoi
                    val body = EcrireFamille.corps(concerne, sujet, corps)
                    portee.launch {
                        erreur = null
                        try {
                            val r = modele.cles.executer(MessagerieFamille.intention(body)) { k -> client.ecrireALaFamille(body, k) }
                            envoi(MessagerieFamille.libelleEnvoye(r))
                        } catch (e: ErreurApi.NonAuthentifie) {
                            modele.sessionPerdue()
                        } catch (e: ErreurApi.HorsLigne) {
                            erreur = EcrireFamille.MESSAGE_COUPURE
                        } catch (e: kotlinx.coroutines.CancellationException) {
                            throw e
                        } catch (e: Exception) {
                            erreur = e.message
                        } finally {
                            enCours = false
                        }
                    }
                }) { Text("Envoyer") }
            },
            dismissButton = { TextButton(onClick = { confirmer = false }) { Text("Modifier") } },
        )
    }
}

// ---------- Pièce jointe : affichée dans l'appli, rien de durable sur le téléphone ----------

private sealed interface EtatPiece {
    data object Chargement : EtatPiece
    data class Images(val pages: List<Bitmap>) : EtatPiece
    data class Texte(val contenu: String) : EtatPiece
    data class Echec(val message: String) : EtatPiece
}

/** Décodée à la taille utile : une photo de plusieurs dizaines de mégapixels ferait tomber l'appli à l'affichage. */
private fun decoderReduite(octets: ByteArray): Bitmap? {
    val bornes = BitmapFactory.Options().apply { inJustDecodeBounds = true }
    BitmapFactory.decodeByteArray(octets, 0, octets.size, bornes)
    if (bornes.outWidth <= 0 || bornes.outHeight <= 0) return null
    val options = BitmapFactory.Options().apply { inSampleSize = PhotoFacture.echantillon(bornes.outWidth, bornes.outHeight) }
    return BitmapFactory.decodeByteArray(octets, 0, octets.size, options)
}

@Composable
private fun VisionneusePiece(modele: AppModele, piece: MsgPiece, retour: () -> Unit) {
    val client = modele.client!!
    Visionneuse(modele, piece.id, piece.nom, piece.mimeType, "Retour au message", { client.octetsPieceMessage(piece.id) }, retour)
}

/** Lecture en mémoire d'un fichier joint (message, travail du cahier) : PDF, image ou texte. */
@Composable
internal fun Visionneuse(
    modele: AppModele,
    cle: String,
    nom: String,
    mimeType: String,
    libelleRetour: String,
    charger: suspend () -> ByteArray,
    retour: () -> Unit,
) {
    val contexte = LocalContext.current
    val largeur = contexte.resources.displayMetrics.widthPixels
    var etat by remember(cle) { mutableStateOf<EtatPiece>(EtatPiece.Chargement) }
    LaunchedEffect(cle) {
        etat = try {
            val octets = charger()
            withContext(Dispatchers.IO) {
                when (PiecesMessage.genre(mimeType)) {
                    GenrePiece.PDF -> EtatPiece.Images(rendre(contexte, octets, largeur))
                    GenrePiece.IMAGE -> decoderReduite(octets)
                        ?.let { EtatPiece.Images(listOf(it)) } ?: EtatPiece.Echec(PiecesMessage.ILLISIBLE)
                    GenrePiece.TEXTE -> EtatPiece.Texte(octets.decodeToString())
                    GenrePiece.AUTRE -> EtatPiece.Echec(PiecesMessage.ILLISIBLE)
                }
            }
        } catch (e: ErreurApi.NonAuthentifie) {
            modele.sessionPerdue()
            EtatPiece.Chargement
        } catch (e: kotlinx.coroutines.CancellationException) {
            throw e
        } catch (e: ErreurApi.HorsLigne) {
            EtatPiece.Echec("Connexion impossible : la pièce jointe n'a pas pu être ouverte.")
        } catch (e: ErreurApi.Introuvable) {
            EtatPiece.Echec(PiecesMessage.INTROUVABLE)
        } catch (e: Exception) {
            EtatPiece.Echec(e.message ?: PiecesMessage.ILLISIBLE)
        }
    }
    Column(Modifier.verticalScroll(rememberScrollState()), verticalArrangement = Arrangement.spacedBy(8.dp)) {
        OutlinedButton(onClick = retour, modifier = Modifier.heightIn(min = 48.dp)) { Text(libelleRetour) }
        Titre(nom)
        when (val e = etat) {
            EtatPiece.Chargement -> Text("Ouverture de la pièce jointe…")
            is EtatPiece.Echec -> MessageErreur(e.message)
            is EtatPiece.Texte -> Text(e.contenu)
            is EtatPiece.Images -> e.pages.forEachIndexed { i, p ->
                Image(
                    p.asImageBitmap(), contentDescription = null, contentScale = ContentScale.FillWidth,
                    modifier = Modifier.fillMaxWidth().semantics { contentDescription = "Page ${i + 1} sur ${e.pages.size}" },
                )
            }
        }
    }
}

// ---------- Mon compte : appareils, déconnexion, établissements ----------

@Composable
fun EcranProfil(modele: AppModele, c: EtatConnexion.Connecte) {
    val client = modele.client!!
    var erreur by remember { mutableStateOf<String?>(null) }
    val portee = rememberCoroutineScope()
    Column(Modifier.verticalScroll(rememberScrollState()), verticalArrangement = Arrangement.spacedBy(8.dp)) {
        Titre("Mon compte")
        Ligne(c.me.email, "${modele.actif?.nom ?: ""} · rôle : ${c.me.role}")
        Ligne(
            "Passkeys : ${c.me.passkeyCount}",
            if (c.me.passkeyCount == 0L) "Ajoutez une passkey : elle sera bientôt obligatoire." else "Connexion sans mot de passe active.",
        )
        if (c.me.passkeyCount == 0L) {
            // M3 (MB1) : la passkey se crée ici aussi, sans attendre qu'elle soit exigée (le serveur redemande le
            // mot de passe actuel pour l'enregistrer).
            var mdp by remember { mutableStateOf("") }
            OutlinedTextField(
                mdp, { mdp = it },
                label = { Text("Mot de passe actuel") },
                singleLine = true,
                visualTransformation = PasswordVisualTransformation(),
                keyboardOptions = KeyboardOptions(keyboardType = KeyboardType.Password),
                modifier = Modifier.fillMaxWidth().testTag("profil-mdp"),
            )
            Button(
                onClick = { modele.enroler(mdp); mdp = "" },
                enabled = mdp.isNotEmpty() && !modele.occupe,
                modifier = Modifier.fillMaxWidth().heightIn(min = 48.dp).testTag("profil-passkey"),
            ) { Text("Ajouter une passkey") }
            MessageErreur(modele.erreur)
        }
        SectionCasquettes(modele) // socle 6, P12 (Casquettes.kt)
        SectionMesAutresComptes(modele, c.me.email) // transverse individu (MesAutresComptes.kt)
        if (c.espace.profil == Profil.PERSONNEL) SectionMonEspaceRh(modele) // socle 49, RH-S1 (MonEspaceRh.kt)
        if (c.espace.profil == Profil.PERSONNEL) SectionMesBulletins(modele) // socle 49, RH16 (MesBulletins.kt)
        if (c.espace.profil == Profil.PERSONNEL) SectionMesVariablesPaie(modele) // socle 49, RH-M1 (MesVariablesPaie.kt)
        Titre("Appareils connectés")
        Chargeur("sessions", modele::sessionPerdue, { Lecture(client.sessions(), false, System.currentTimeMillis()) }) { sessions, recharger ->
            sessions.forEach { s ->
                Row(Modifier.fillMaxWidth()) {
                    Column(Modifier.weight(1f)) {
                        // Libellé issu du User-Agent : affiché comme texte brut (E8).
                        Ligne(
                            (s.appareil ?: "Appareil inconnu").take(60) + if (s.courante) " (cet appareil)" else "",
                            "${if (s.client == "mobile") "Appli" else "Web"} · vu le ${dateFr(s.lastSeenAt)}",
                        )
                    }
                    if (!s.courante) {
                        TextButton(onClick = {
                            portee.launch {
                                try {
                                    client.revoquerSession(s.id)
                                    recharger()
                                } catch (e: ErreurApi.NonAuthentifie) {
                                    modele.sessionPerdue()
                                } catch (e: ErreurApi) {
                                    erreur = e.message
                                }
                            }
                        }, modifier = Modifier.heightIn(min = 48.dp)) { Text("Déconnecter") }
                    }
                }
                HorizontalDivider()
            }
        }
        MessageErreur(erreur)
        SectionSurCeTelephone(modele) // MB7 (SurCeTelephone.kt)
        if (modele.rattachements.size > 1) {
            Titre("Changer d'établissement")
            modele.rattachements.filter { it.baseUrl != modele.actif?.baseUrl }.forEach { r ->
                TextButton(onClick = { modele.choisir(r) }, modifier = Modifier.heightIn(min = 48.dp)) { Text(r.nom ?: r.slug) }
            }
        }
        Row(verticalAlignment = Alignment.CenterVertically) {
            Switch(checked = modele.postePartage, onCheckedChange = { modele.reglerPostePartage(it) }, modifier = Modifier.testTag("poste-partage"))
            Text("Appareil partagé entre plusieurs agents", Modifier.padding(start = 8.dp))
        }
        Button(onClick = { modele.deconnexion() }, modifier = Modifier.fillMaxWidth().heightIn(min = 48.dp)) {
            Text(if (modele.postePartage) "Changer d'agent" else "Se déconnecter")
        }
    }
}
