package fr.scolia.mobile.app.ecrans

import android.content.Context
import android.graphics.Bitmap
import android.graphics.BitmapFactory
import android.net.Uri
import android.provider.OpenableColumns
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.result.PickVisualMediaRequest
import androidx.activity.result.contract.ActivityResultContracts
import androidx.compose.foundation.Image
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.selection.toggleable
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.Button
import androidx.compose.material3.Checkbox
import androidx.compose.material3.FilterChip
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedButton
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.key
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateMapOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.produceState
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
import fr.scolia.mobile.app.AppModele
import fr.scolia.mobile.app.ui.Chargeur
import fr.scolia.mobile.app.ui.DIALOGUE_SECURISE
import fr.scolia.mobile.app.ui.Ligne
import fr.scolia.mobile.app.ui.MessageErreur
import fr.scolia.mobile.app.ui.MiseAJour
import fr.scolia.mobile.app.ui.Titre
import fr.scolia.mobile.core.ApercuRelance
import fr.scolia.mobile.core.BrouillonPublication
import fr.scolia.mobile.core.EnfantSortie
import fr.scolia.mobile.core.ErreurApi
import fr.scolia.mobile.core.EspaceFamilleSortie
import fr.scolia.mobile.core.FichiersVoyage
import fr.scolia.mobile.core.FilDuVoyage
import fr.scolia.mobile.core.Lecture
import fr.scolia.mobile.core.NatureFichier
import fr.scolia.mobile.core.PageSortieFamille
import fr.scolia.mobile.core.PhotoChoisie
import fr.scolia.mobile.core.PiecesVues
import fr.scolia.mobile.core.PieceDemandee
import fr.scolia.mobile.core.PreparationPublication
import fr.scolia.mobile.core.PublicationJournal
import fr.scolia.mobile.core.ReponseSortieBody
import fr.scolia.mobile.core.Signatures
import fr.scolia.mobile.core.Voyages
import fr.scolia.mobile.core.apercuRelanceVoyage
import fr.scolia.mobile.core.astEnfantSortie
import fr.scolia.mobile.core.carteAssistance
import fr.scolia.mobile.core.contenuCarteAssistance
import fr.scolia.mobile.core.deposerCarteAssistance
import fr.scolia.mobile.core.deposerPieceSortie
import fr.scolia.mobile.core.elevesDuVoyage
import fr.scolia.mobile.core.fermerFilVoyage
import fr.scolia.mobile.core.filVoyage
import fr.scolia.mobile.core.noterPieceVue
import fr.scolia.mobile.core.ouvrirFilVoyage
import fr.scolia.mobile.core.pageSortieFamille
import fr.scolia.mobile.core.photoFilVoyage
import fr.scolia.mobile.core.prevenirPublicationVoyage
import fr.scolia.mobile.core.publierFilVoyage
import fr.scolia.mobile.core.relancerVoyage
import fr.scolia.mobile.core.relirePieceSortie
import fr.scolia.mobile.core.repondreSortie
import fr.scolia.mobile.core.retirerPublicationVoyage
import fr.scolia.mobile.core.suiviSignatures
import java.time.Instant
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext

// Gestes des sorties scolaires : fil du voyage, carte d'assistance, espace famille d'une sortie, suivi des signatures.
// Le serveur décide de tout (un 403 ou un 404 masque la section) ; rien ne part sans confirmation ; rien hors ligne.

// ---------- Communs ----------

/** Un envoi à la fois. La clé d'idempotence est gardée tant que l'issue est incertaine. */
private class EnvoiVoyage(private val modele: AppModele, private val portee: CoroutineScope) {
    var enCours by mutableStateOf(false)
        private set
    var message by mutableStateOf<String?>(null)
    var erreur by mutableStateOf<String?>(null)

    fun lancer(intention: String, bloc: suspend (cle: String) -> String) = tenter { message = modele.cles.executer(intention) { k -> bloc(k) } }

    fun tenter(bloc: suspend () -> Unit) {
        if (enCours) return
        enCours = true
        message = null
        erreur = null
        portee.launch {
            try {
                bloc()
            } catch (x: CancellationException) {
                throw x
            } catch (x: Exception) {
                when (x) {
                    is ErreurApi.NonAuthentifie -> modele.sessionPerdue()
                    is ErreurApi.AppliTropAncienne -> MiseAJour.exiger(x.message)
                    is ErreurApi.HorsLigne -> erreur = "Pas de réseau : rien n'est confirmé. Réessayez, l'envoi ne sera pas fait deux fois."
                    else -> erreur = x.message ?: "L'opération a échoué."
                }
            } finally {
                enCours = false
            }
        }
    }

    @Composable
    fun Retour() {
        message?.let { Text(it, Modifier.testTag("voyage-message"), style = MaterialTheme.typography.titleMedium) }
        MessageErreur(erreur)
        if (enCours) Text("Un instant…")
    }
}

@Composable
private fun rememberEnvoi(modele: AppModele): EnvoiVoyage {
    val portee = rememberCoroutineScope()
    return remember { EnvoiVoyage(modele, portee) }
}

/** `bouton` absent : information seulement. */
private class DemandeVoyage(val titre: String, val texte: String, val bouton: String?, val action: () -> Unit = {})

@Composable
private fun ConfirmationVoyage(demande: DemandeVoyage?, fermer: () -> Unit) {
    val d = demande ?: return
    AlertDialog(
        onDismissRequest = fermer,
        title = { Text(d.titre) },
        text = { Text(d.texte) },
        confirmButton = {
            d.bouton?.let { libelle ->
                TextButton(onClick = { fermer(); d.action() }, modifier = Modifier.testTag("voyage-confirmer")) { Text(libelle) }
            }
        },
        dismissButton = { TextButton(onClick = fermer) { Text(if (d.bouton == null) "Fermer" else "Annuler") } },
        properties = DIALOGUE_SECURISE,
    )
}

/** `null` quand la personne n'a pas accès : la section ne s'affiche pas. */
private suspend fun <T> siPermis(bloc: suspend () -> T): Lecture<T?> {
    val v = try {
        bloc()
    } catch (e: ErreurApi.Interdit) {
        null
    } catch (e: ErreurApi.Introuvable) {
        null
    }
    return Lecture(v, false, System.currentTimeMillis())
}

private fun imageBornee(octets: ByteArray, cote: Int): Bitmap? {
    val bornes = BitmapFactory.Options().apply { inJustDecodeBounds = true }
    BitmapFactory.decodeByteArray(octets, 0, octets.size, bornes)
    if (bornes.outWidth <= 0 || bornes.outHeight <= 0) return null
    var n = 1
    while (maxOf(bornes.outWidth, bornes.outHeight) / n > cote) n *= 2
    return BitmapFactory.decodeByteArray(octets, 0, octets.size, BitmapFactory.Options().apply { inSampleSize = n })
}

@Composable
private fun ImagePleine(image: Bitmap, description: String) {
    Image(
        image.asImageBitmap(), contentDescription = null, contentScale = ContentScale.FillWidth,
        modifier = Modifier.fillMaxWidth().semantics { contentDescription = description },
    )
}

/** Fichier relu : PDF et images s'affichent dans l'appli (en mémoire) ; un autre type s'enregistre à la demande. */
@Composable
private fun FichierLu(nom: String, octets: ByteArray, fermer: () -> Unit) {
    val contexte = LocalContext.current
    val portee = rememberCoroutineScope()
    var message by remember(octets) { mutableStateOf<String?>(null) }
    val enregistrer = rememberLauncherForActivityResult(ActivityResultContracts.CreateDocument("*/*")) { uri ->
        if (uri != null) {
            portee.launch {
                message = withContext(Dispatchers.IO) {
                    runCatching { contexte.contentResolver.openOutputStream(uri)!!.use { it.write(octets) } }
                        .fold({ "« $nom » enregistré." }, { "Le fichier n'a pas pu être enregistré." })
                }
            }
        }
    }
    OutlinedButton(onClick = fermer, modifier = Modifier.heightIn(min = 48.dp)) { Text("Fermer « $nom »") }
    val nature = FichiersVoyage.nature(octets)
    if (nature == NatureFichier.AUTRE) {
        OutlinedButton(onClick = { enregistrer.launch(nom) }, modifier = Modifier.heightIn(min = 48.dp)) { Text("Enregistrer le fichier") }
        message?.let { Text(it) }
        return
    }
    val largeur = contexte.resources.displayMetrics.widthPixels
    val pages by produceState<List<Bitmap>?>(null, octets) {
        value = withContext(Dispatchers.IO) {
            runCatching { if (nature == NatureFichier.PDF) rendre(contexte, octets, largeur) else listOfNotNull(imageBornee(octets, 2048)) }
                .getOrDefault(emptyList())
        }
    }
    val p = pages
    when {
        p == null -> Text("Ouverture…")
        p.isEmpty() -> MessageErreur("Ce fichier est illisible.")
        else -> p.forEachIndexed { i, image -> ImagePleine(image, "$nom, page ${i + 1} sur ${p.size}") }
    }
}

/** Fichier choisi, préparé sur l'appareil (photo réduite, sans métadonnées ; PDF tel quel). `null` : refusé. */
private suspend fun preparerChoix(contexte: Context, uri: Uri): Pair<String, ByteArray>? = withContext(Dispatchers.IO) {
    try {
        val choisi = contexte.contentResolver.query(uri, arrayOf(OpenableColumns.DISPLAY_NAME), null, null, null)?.use {
            if (it.moveToFirst()) it.getString(0) else null
        }
        PhotoJustificatif.preparer(contexte.contentResolver, uri, Instant.now().toEpochMilli().toString())
            ?.let { FichiersVoyage.nomDepot(choisi, it.nom) to it.octets }
    } catch (e: java.io.IOException) {
        null
    } catch (e: SecurityException) {
        null
    }
}

// ---------- Fil du voyage ----------

/** Une publication, telle que la lisent les familles et l'équipe ; les photos se chargent à la demande. */
@Composable
internal fun PublicationDuVoyage(modele: AppModele, sortieId: String, p: PublicationJournal) {
    val client = modele.client!!
    var montrees by remember(p.id) { mutableStateOf(false) }
    Text(FilDuVoyage.titre(p), style = MaterialTheme.typography.labelLarge)
    if (p.texte.isNotBlank()) Text(p.texte)
    Voyages.libelleVoirPhotos(p)?.let { libelle ->
        if (!montrees) {
            TextButton(onClick = { montrees = true }, modifier = Modifier.heightIn(min = 48.dp).testTag("fil-photos-${p.id}")) { Text(libelle) }
        } else {
            p.photos.forEachIndexed { i, photo ->
                key(photo.id) {
                    Chargeur("photo-${photo.id}", modele::sessionPerdue, {
                        siPermis {
                            val octets = client.photoFilVoyage(sortieId, photo.id)
                            withContext(Dispatchers.Default) { imageBornee(octets, 1280) }
                        }
                    }) { image, _ ->
                        if (image == null) Text("Photo indisponible.") else ImagePleine(image, "Photo ${i + 1} du voyage")
                    }
                }
            }
        }
    }
    FilDuVoyage.mentionMasquees(p)?.let { Text(it, style = MaterialTheme.typography.bodySmall) }
}

/** Fil côté équipe : absent pour qui ne peut pas publier. */
@Composable
internal fun FilEquipeVoyage(modele: AppModele, id: String) {
    val client = modele.client!!
    val contexte = LocalContext.current
    val portee = rememberCoroutineScope()
    val envoi = rememberEnvoi(modele)
    var version by remember { mutableIntStateOf(0) }
    var demande by remember { mutableStateOf<DemandeVoyage?>(null) }
    var brouillon by remember { mutableStateOf(BrouillonPublication()) }
    var preparation by remember { mutableStateOf(false) }

    val choisir = rememberLauncherForActivityResult(ActivityResultContracts.PickVisualMedia()) { uri: Uri? ->
        if (uri != null) {
            // Autre photo, autres élèves : rien de ce qui a été déclaré pour la précédente ne vaut pour elle.
            brouillon = brouillon.avecPhoto(null)
            preparation = true
            envoi.erreur = null
            portee.launch {
                val pret = preparerChoix(contexte, uri)
                if (pret == null || FichiersVoyage.nature(pret.second) != NatureFichier.IMAGE) {
                    envoi.erreur = "Image illisible ou trop lourde."
                } else if (brouillon.photoPossible) {
                    brouillon = brouillon.avecPhoto(PhotoChoisie(pret.first, pret.second))
                }
                preparation = false
            }
        }
    }

    Titre("Fil du voyage")
    Text("Les familles des participants lisent ici les nouvelles du voyage.", style = MaterialTheme.typography.bodySmall)
    envoi.Retour()
    Chargeur("fil-$id-$version", modele::sessionPerdue, { siPermis { client.filVoyage(id) } }) { fil, _ ->
        if (fil == null) {
            Text("Le fil ne vous est pas accessible.")
            return@Chargeur
        }
        if (!fil.actif) {
            Button(
                enabled = !envoi.enCours,
                modifier = Modifier.heightIn(min = 48.dp).testTag("fil-ouvrir"),
                onClick = {
                    demande = DemandeVoyage("Ouvrir le fil ?", "Les familles des participants pourront lire les nouvelles publiées.", "Ouvrir") {
                        envoi.lancer("voyage-fil-ouvrir:$id") { k -> client.ouvrirFilVoyage(id, k); version++; "Fil ouvert." }
                    }
                },
            ) { Text("Ouvrir le fil") }
        }
        if (fil.fermeLe != null) Text("Le fil est fermé.")
        fil.publications.forEach { p ->
            key(p.id) {
                PublicationDuVoyage(modele, id, p)
                if (p.retiree != true && fil.ouvert) {
                    TextButton(
                        enabled = !envoi.enCours,
                        modifier = Modifier.heightIn(min = 48.dp).testTag("fil-prevenir-${p.id}"),
                        onClick = {
                            demande = DemandeVoyage("Prévenir les familles ?", "Les familles des participants recevront un avis : des nouvelles sont à lire.", "Prévenir") {
                                envoi.lancer("voyage-fil-prevenir:${p.id}") { k -> client.prevenirPublicationVoyage(id, p.id, k); "Familles prévenues." }
                            }
                        },
                    ) { Text("Prévenir les familles") }
                }
                if (p.retiree != true) {
                    TextButton(
                        enabled = !envoi.enCours,
                        modifier = Modifier.heightIn(min = 48.dp).testTag("fil-retirer-${p.id}"),
                        onClick = {
                            demande = DemandeVoyage("Retirer la publication ?", "Les familles ne la verront plus.", "Retirer") {
                                envoi.lancer("voyage-fil-retirer:${p.id}") { k -> client.retirerPublicationVoyage(id, p.id, k); version++; "Publication retirée." }
                            }
                        },
                    ) { Text("Retirer la publication") }
                }
                HorizontalDivider()
            }
        }
        if (fil.ouvert) {
            RedactionPublication(
                modele, id, brouillon, surChange = { brouillon = it },
                actif = !envoi.enCours && !preparation, preparation = preparation,
                choisirPhoto = { choisir.launch(PickVisualMediaRequest(ActivityResultContracts.PickVisualMedia.ImageOnly)) },
                publier = {
                    when (val r = FilDuVoyage.preparer(brouillon)) {
                        is PreparationPublication.Refus -> envoi.erreur = r.message
                        is PreparationPublication.Prete -> {
                            val corps = r.corps
                            val avec = when {
                                corps.photos.isEmpty() -> "Sans photo."
                                corps.aucunEleveIdentifiable -> "Avec une photo où vous déclarez qu'aucun élève n'est identifiable."
                                else -> "Avec une photo montrant ${corps.photos.first().eleves.size} élève(s) coché(s)."
                            }
                            demande = DemandeVoyage("Publier aux familles ?", avec, "Publier") {
                                envoi.lancer(FilDuVoyage.intention(id, corps)) { k ->
                                    client.publierFilVoyage(id, corps, k)
                                    brouillon = BrouillonPublication(nature = brouillon.nature)
                                    version++
                                    "Publié."
                                }
                            }
                        }
                    }
                },
            )
            TextButton(
                enabled = !envoi.enCours,
                modifier = Modifier.heightIn(min = 48.dp).testTag("fil-fermer"),
                onClick = {
                    demande = DemandeVoyage("Fermer le fil ?", "Plus aucune publication ne sera possible.", "Fermer le fil") {
                        envoi.lancer("voyage-fil-fermer:$id") { k -> client.fermerFilVoyage(id, k); version++; "Fil fermé : plus de nouvelle publication." }
                    }
                },
            ) { Text("Fermer le fil") }
        }
    }
    ConfirmationVoyage(demande) { demande = null }
}

@Composable
private fun RedactionPublication(
    modele: AppModele,
    id: String,
    b: BrouillonPublication,
    surChange: (BrouillonPublication) -> Unit,
    actif: Boolean,
    preparation: Boolean,
    choisirPhoto: () -> Unit,
    publier: () -> Unit,
) {
    val client = modele.client!!
    Text("Type de publication", style = MaterialTheme.typography.labelLarge)
    FilDuVoyage.NATURES.forEach { (code, libelle) ->
        FilterChip(b.nature == code, { surChange(b.avecNature(code)) }, { Text(libelle) }, Modifier.heightIn(min = 48.dp))
    }
    OutlinedTextField(b.texte, { surChange(b.copy(texte = it)) }, label = { Text("Nouvelle aux familles") }, minLines = 3, modifier = Modifier.fillMaxWidth().testTag("fil-texte"))
    if (b.photoPossible) {
        OutlinedButton(onClick = choisirPhoto, enabled = actif, modifier = Modifier.heightIn(min = 48.dp).testTag("fil-choisir")) {
            Text(if (b.photo == null) "Joindre une photo (facultative)" else "Changer de photo")
        }
    }
    if (preparation) Text("Préparation de la photo…")
    b.photo?.let { photo ->
        val apercu = remember(photo) { imageBornee(photo.octets, 640) }
        apercu?.let { ImagePleine(it, "Photo à publier") }
        TextButton(onClick = { surChange(b.avecPhoto(null)) }, modifier = Modifier.heightIn(min = 48.dp)) { Text("Retirer la photo") }
        Coche("Aucun élève n'est identifiable sur la photo", b.aucunEleve, "fil-aucun") { surChange(b.avecAucunEleve(it)) }
        if (!b.aucunEleve) {
            Text("Élèves visibles sur la photo", style = MaterialTheme.typography.labelLarge)
            Chargeur("eleves-$id", modele::sessionPerdue, { siPermis { client.elevesDuVoyage(id) } }) { eleves, _ ->
                if (eleves == null) Text("La liste des élèves ne vous est pas accessible.")
                eleves?.forEach { e ->
                    Coche("${e.prenom} ${e.nom}", e.eleveId in b.visibles, "fil-eleve-${e.eleveId}") { surChange(b.bascule(e.eleveId)) }
                }
            }
        }
    }
    Button(onClick = publier, enabled = actif, modifier = Modifier.heightIn(min = 48.dp).testTag("fil-publier")) { Text("Publier") }
}

@Composable
private fun Coche(libelle: String, coche: Boolean, tag: String, surChange: (Boolean) -> Unit) {
    Row(
        Modifier.fillMaxWidth().heightIn(min = 48.dp).toggleable(value = coche, role = Role.Checkbox, onValueChange = surChange).testTag(tag),
        verticalAlignment = Alignment.CenterVertically,
        horizontalArrangement = Arrangement.spacedBy(8.dp),
    ) {
        Checkbox(checked = coche, onCheckedChange = null)
        Text(libelle)
    }
}

// ---------- Carte d'assistance ----------

@Composable
internal fun CarteAssistanceVoyage(modele: AppModele, id: String) {
    val client = modele.client!!
    val contexte = LocalContext.current
    val envoi = rememberEnvoi(modele)
    var version by remember { mutableIntStateOf(0) }
    var demande by remember { mutableStateOf<DemandeVoyage?>(null) }
    var ouverte by remember { mutableStateOf<Pair<String, ByteArray>?>(null) }
    val choisir = rememberLauncherForActivityResult(ActivityResultContracts.OpenDocument()) { uri ->
        if (uri != null) {
            envoi.tenter {
                val pret = preparerChoix(contexte, uri) ?: throw IllegalStateException(FichiersVoyage.MESSAGE_REFUS)
                val (nom, octets) = pret
                demande = DemandeVoyage("Déposer la carte ?", "« $nom » deviendra la carte d'assistance de tout l'établissement, pour toutes les sorties.", "Déposer") {
                    envoi.lancer(FichiersVoyage.intention("voyage-carte", octets)) { k ->
                        client.deposerCarteAssistance(id, nom, octets, k)
                        ouverte = null
                        version++
                        "Carte d'assistance enregistrée."
                    }
                }
            }
        }
    }

    Titre("Carte d'assistance")
    envoi.Retour()
    Chargeur("carte-$id-$version", modele::sessionPerdue, { siPermis { client.carteAssistance(id) } }) { c, _ ->
        if (c == null) {
            Text("La carte ne vous est pas accessible.")
            return@Chargeur
        }
        val nom = c.nom
        val lue = ouverte
        when {
            nom == null -> Text("Aucune carte déposée par l'établissement.")
            lue != null -> FichierLu(lue.first, lue.second) { ouverte = null }
            else -> OutlinedButton(
                enabled = !envoi.enCours,
                modifier = Modifier.heightIn(min = 48.dp).testTag("carte-ouvrir"),
                onClick = { envoi.tenter { ouverte = nom to client.contenuCarteAssistance(id) } },
            ) { Text("Ouvrir la carte ($nom)") }
        }
        if (c.peutDeposer) {
            OutlinedButton(
                enabled = !envoi.enCours,
                modifier = Modifier.heightIn(min = 48.dp).testTag("carte-deposer"),
                onClick = { choisir.launch(FichiersVoyage.TYPES_CHOISIS) },
            ) { Text("Déposer ou remplacer la carte (commune à toutes les sorties)") }
        }
    }
    ConfirmationVoyage(demande) { demande = null }
}

// ---------- Espace famille d'une sortie ----------

private data class CiblePiece(val participant: String, val prenom: String, val piece: PieceDemandee)

@Composable
internal fun EspaceFamilleDeLaSortie(modele: AppModele, id: String) {
    val client = modele.client!!
    val contexte = LocalContext.current
    val envoi = rememberEnvoi(modele)
    var version by remember(id) { mutableIntStateOf(0) }
    var demande by remember { mutableStateOf<DemandeVoyage?>(null) }
    var cible by remember { mutableStateOf<CiblePiece?>(null) }
    // Fichier relu : sous la pièce concernée (clé « participant:pièce »).
    var ouverte by remember { mutableStateOf<Triple<String, String, ByteArray>?>(null) }
    // Autorisation de sortie du territoire préparée (PDF en mémoire), sous l'enfant concerné.
    var ast by remember { mutableStateOf<Pair<String, ByteArray>?>(null) }
    val telephones = remember(id) { mutableStateMapOf<String, String>() }
    val choisir = rememberLauncherForActivityResult(ActivityResultContracts.OpenDocument()) { uri ->
        val c = cible
        if (uri != null && c != null) {
            envoi.tenter {
                val (nom, octets) = preparerChoix(contexte, uri) ?: throw IllegalStateException(FichiersVoyage.MESSAGE_REFUS)
                demande = DemandeVoyage("Envoyer le document ?", "« $nom » pour ${c.prenom} : ${c.piece.libelle}.", "Envoyer") {
                    envoi.lancer(FichiersVoyage.intention("voyage-piece:${c.participant}:${c.piece.id}", octets)) { k ->
                        client.deposerPieceSortie(id, c.participant, c.piece.id, nom, octets, k)
                        ouverte = null
                        version++
                        "Document envoyé."
                    }
                }
            }
        }
    }

    fun repondre(enfant: EnfantSortie, r: ReponseSortieBody, question: String, fait: String) {
        demande = DemandeVoyage("Confirmer ?", question, "Confirmer") {
            envoi.lancer("voyage-reponse:${enfant.participantId}:${r.panier}:${r.telephone}") { k ->
                client.repondreSortie(id, enfant.participantId, r, k)
                version++
                fait
            }
        }
    }

    envoi.Retour()
    Chargeur("sortie-famille-$id-$version", modele::sessionPerdue, { siPermis { client.pageSortieFamille(id) } }) { page, _ ->
        if (page == null) {
            Text("Information non disponible.")
            return@Chargeur
        }
        InformationsDeLaSortie(page)
        page.enfants.forEach { e ->
            Titre("Pour ${e.prenom}")
            if (!e.peutRepondre) {
                Text("Les réponses et les documents sont donnés par un responsable légal.")
            } else {
                OutlinedButton(
                    enabled = !envoi.enCours,
                    modifier = Modifier.fillMaxWidth().heightIn(min = 48.dp).testTag("ast-${e.participantId}"),
                    onClick = { envoi.tenter { ast = e.participantId to client.astEnfantSortie(id, e.participantId) } },
                ) { Text("Voir l'autorisation de sortie du territoire (PDF)") }
                ast?.takeIf { it.first == e.participantId }?.let { lu -> FichierLu("Autorisation de sortie du territoire.pdf", lu.second) { ast = null } }
                if (page.info.demanderPanier) {
                    Text("Panier-repas", style = MaterialTheme.typography.labelLarge)
                    Text(EspaceFamilleSortie.libellePanier(e.panier))
                    if (page.reponsesOuvertes) {
                        listOf(
                            EspaceFamilleSortie.PANIER_ETABLISSEMENT to "Panier préparé par l'établissement",
                            EspaceFamilleSortie.PANIER_FAMILLE to "Repas préparé à la maison",
                        ).forEach { (code, libelle) ->
                            OutlinedButton(
                                enabled = !envoi.enCours,
                                modifier = Modifier.fillMaxWidth().heightIn(min = 48.dp).testTag("panier-$code-${e.participantId}"),
                                onClick = { repondre(e, ReponseSortieBody(panier = code), "Pour ${e.prenom} : $libelle.", "Choix du panier enregistré.") },
                            ) { Text(libelle) }
                        }
                    }
                }
                if (page.info.demanderTelephone) {
                    val saisi = telephones[e.participantId] ?: e.telephone.orEmpty()
                    OutlinedTextField(
                        saisi, { telephones[e.participantId] = it.take(30) }, label = { Text("Votre téléphone pendant la sortie") },
                        supportingText = { Text("Communiqué aux seuls responsables et accompagnateurs de la sortie.") },
                        singleLine = true, modifier = Modifier.fillMaxWidth().testTag("telephone-${e.participantId}"),
                    )
                    OutlinedButton(
                        enabled = !envoi.enCours,
                        modifier = Modifier.heightIn(min = 48.dp),
                        onClick = {
                            val question = if (saisi.isBlank()) "Effacer votre téléphone pour cette sortie." else "Enregistrer le numéro $saisi."
                            repondre(e, ReponseSortieBody(telephone = saisi.trim()), question, "Téléphone enregistré.")
                        },
                    ) { Text("Enregistrer le téléphone") }
                }
                if (page.pieces.isNotEmpty()) Text("Documents demandés", style = MaterialTheme.typography.labelLarge)
                page.pieces.forEach { piece ->
                    val depot = EspaceFamilleSortie.depot(e, piece.id)
                    Ligne(piece.libelle, listOfNotNull(piece.consigne, EspaceFamilleSortie.dateLimite(piece), EspaceFamilleSortie.etatPiece(depot)).joinToString("\n"))
                    depot?.nom?.let { nom ->
                        TextButton(
                            enabled = !envoi.enCours,
                            modifier = Modifier.heightIn(min = 48.dp),
                            onClick = { envoi.tenter { ouverte = Triple("${e.participantId}:${piece.id}", nom, client.relirePieceSortie(id, e.participantId, piece.id)) } },
                        ) { Text("Revoir $nom") }
                    }
                    ouverte?.takeIf { it.first == "${e.participantId}:${piece.id}" }?.let { lu -> FichierLu(lu.second, lu.third) { ouverte = null } }
                    if (page.reponsesOuvertes) {
                        OutlinedButton(
                            enabled = !envoi.enCours,
                            modifier = Modifier.heightIn(min = 48.dp).testTag("deposer-${e.participantId}-${piece.id}"),
                            onClick = {
                                cible = CiblePiece(e.participantId, e.prenom, piece)
                                choisir.launch(FichiersVoyage.TYPES_CHOISIS)
                            },
                        ) { Text("Choisir un PDF ou une photo") }
                    }
                }
            }
        }
    }
    ConfirmationVoyage(demande) { demande = null }
}

@Composable
private fun InformationsDeLaSortie(page: PageSortieFamille) {
    Titre(page.titre)
    EspaceFamilleSortie.informations(page).forEach { Text(it) }
    EspaceFamilleSortie.libelleReunion(page.reunion)?.let { Text(it, Modifier.testTag("reunion-parents"), style = MaterialTheme.typography.titleSmall) }
    EspaceFamilleSortie.textesOrganisateur(page.info).forEach { (titre, texte) ->
        Text(titre, style = MaterialTheme.typography.labelLarge)
        Text(texte)
    }
}

// ---------- Suivi des signatures ----------

@Composable
internal fun SuiviSignaturesVoyage(modele: AppModele, id: String) {
    val client = modele.client!!
    val envoi = rememberEnvoi(modele)
    var version by remember { mutableIntStateOf(0) }
    var filtre by remember { mutableStateOf("tous") }
    var demande by remember { mutableStateOf<DemandeVoyage?>(null) }

    fun proposer(a: ApercuRelance) {
        demande = DemandeVoyage("Relancer les familles ?", Signatures.texteApercu(a), "Confirmer la relance".takeIf { a.destinatairesComptes > 0 }) {
            envoi.lancer("voyage-relance:$id") { k ->
                val r = client.relancerVoyage(id, k)
                version++
                "Relance envoyée à ${r.destinatairesComptes} compte(s)."
            }
        }
    }

    Titre("Suivi des signatures")
    envoi.Retour()
    Chargeur("suivi-$id-$version", modele::sessionPerdue, { siPermis { client.suiviSignatures(id) } }) { s, _ ->
        if (s == null) {
            Text("Le suivi ne vous est pas accessible.")
            return@Chargeur
        }
        if (s.campagne == null) {
            Text("Le suivi commence avec la campagne d'autorisations.")
            return@Chargeur
        }
        Text(Signatures.resume(s))
        Signatures.FILTRES.forEach { (code, libelle) ->
            FilterChip(filtre == code, { filtre = code }, { Text(libelle) }, Modifier.heightIn(min = 48.dp).testTag("suivi-filtre-$code"))
        }
        if (Signatures.relancePossible(s)) {
            OutlinedButton(
                enabled = !envoi.enCours,
                modifier = Modifier.heightIn(min = 48.dp).testTag("suivi-relancer"),
                onClick = { envoi.tenter { proposer(client.apercuRelanceVoyage(id)) } },
            ) { Text("Préparer une relance") }
        }
        val visibles = s.lignes.filter { Signatures.garder(it, filtre) }
        if (visibles.isEmpty()) Text("Aucun élève dans ce cas.")
        visibles.forEach { l -> Ligne(Signatures.nom(l), Signatures.detail(l)) }
    }
    ConfirmationVoyage(demande) { demande = null }
}

// ---------- Participants : pièce d'identité vue (encadrement, sur le terrain) ----------

@Composable
internal fun ParticipantsPiecesVoyage(modele: AppModele, id: String) {
    val client = modele.client!!
    val envoi = rememberEnvoi(modele)
    var version by remember { mutableIntStateOf(0) }
    var demande by remember { mutableStateOf<DemandeVoyage?>(null) }

    Titre("Participants")
    Text("Notez « pièce d'identité vue » lors du contrôle : aucune photo, aucune copie.", style = MaterialTheme.typography.bodySmall)
    envoi.Retour()
    Chargeur("participants-$id-$version", modele::sessionPerdue, { siPermis { client.elevesDuVoyage(id) } }) { eleves, _ ->
        if (eleves == null) {
            Text("La liste des participants ne vous est pas accessible.")
            return@Chargeur
        }
        if (eleves.isEmpty()) Text("Aucun participant.")
        eleves.forEach { e ->
            key(e.id.ifEmpty { e.eleveId }) {
                Ligne("${e.prenom} ${e.nom}".trim(), PiecesVues.detail(e))
                if (e.id.isNotEmpty()) {
                    PiecesVues.TYPES.forEach { (type, libelle) ->
                        OutlinedButton(
                            enabled = !envoi.enCours,
                            modifier = Modifier.fillMaxWidth().heightIn(min = 48.dp).testTag("piece-vue-${e.id}-$type"),
                            onClick = {
                                demande = DemandeVoyage("Pièce d'identité vue ?", PiecesVues.question(e, type), "Confirmer") {
                                    envoi.lancer("voyage-piece-vue:$id:${e.id}:$type") { k ->
                                        client.noterPieceVue(id, e.id, type, k)
                                        version++
                                        "Pièce d'identité vue notée pour ${e.prenom}."
                                    }
                                }
                            },
                        ) { Text("Vue : $libelle") }
                    }
                }
                HorizontalDivider()
            }
        }
    }
    ConfirmationVoyage(demande) { demande = null }
}
