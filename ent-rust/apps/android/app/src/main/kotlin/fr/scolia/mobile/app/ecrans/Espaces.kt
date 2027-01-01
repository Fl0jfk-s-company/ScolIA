package fr.scolia.mobile.app.ecrans

import androidx.compose.ui.platform.LocalUriHandler
import fr.scolia.mobile.core.noteEspace
import fr.scolia.mobile.core.NoteEspace
import android.content.Context
import android.net.Uri
import android.graphics.Bitmap
import android.graphics.ImageDecoder
import androidx.activity.result.PickVisualMediaRequest
import fr.scolia.mobile.core.PdfPhotos
import java.io.ByteArrayOutputStream
import java.time.LocalDateTime
import java.time.format.DateTimeFormatter
import android.provider.OpenableColumns
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.result.contract.ActivityResultContracts
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.Card
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedButton
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.unit.dp
import fr.scolia.mobile.app.AppModele
import fr.scolia.mobile.app.ui.Chargeur
import fr.scolia.mobile.app.ui.MessageErreur
import fr.scolia.mobile.app.ui.MiseAJour
import fr.scolia.mobile.app.ui.Titre
import fr.scolia.mobile.core.CollegueEspace
import fr.scolia.mobile.core.ErreurApi
import fr.scolia.mobile.core.Espaces
import fr.scolia.mobile.core.FichierEspace
import fr.scolia.mobile.core.Lecture
import fr.scolia.mobile.core.MODULE_ESPACES
import fr.scolia.mobile.core.colleguesEspace
import fr.scolia.mobile.core.contenuEspace
import fr.scolia.mobile.core.creerDossierEspace
import fr.scolia.mobile.core.envoyerFichierEspace
import fr.scolia.mobile.core.mettreDossierCorbeille
import fr.scolia.mobile.core.mettreFichierCorbeille
import fr.scolia.mobile.core.quitterEspace
import fr.scolia.mobile.core.restaurerCorbeilleEspace
import fr.scolia.mobile.core.restaurerVersionEspace
import fr.scolia.mobile.core.espaces
import fr.scolia.mobile.core.octetsFichierEspace
import fr.scolia.mobile.core.ouvrirMonEspace
import fr.scolia.mobile.core.partagerFichierEspace
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext

/** Où l'on est : un espace et, éventuellement, un dossier. */
private data class Lieu(val espaceId: String, val libelle: String, val dossierId: String? = null, val nom: String? = null)

/**
 * Espaces de travail des personnels (socle 32) : parcourir, enregistrer un fichier sur le téléphone, en envoyer un,
 * créer un dossier, partager avec un collègue, revenir à une version, corbeille et membres. Rien en cache hors ligne.
 */
@Composable
fun EcranEspaces(modele: AppModele) {
    val client = modele.client!!
    var lieux by remember { mutableStateOf<List<Lieu>>(emptyList()) }
    var version by remember { mutableIntStateOf(0) }
    val lieu = lieux.lastOrNull()
    Column(Modifier.verticalScroll(rememberScrollState()), verticalArrangement = Arrangement.spacedBy(8.dp)) {
        if (lieu == null) {
            Titre("Mes espaces")
            RechercheEspaces(modele) { r ->
                lieux = listOf(Lieu(r.espaceId, r.espaceLibelle)) +
                    listOfNotNull((if (r.dossier) r.id else r.dossierParentId)?.let { Lieu(r.espaceId, r.espaceLibelle, it, if (r.dossier) r.nom else null) })
            }
            Chargeur("espaces-$version", modele::sessionPerdue, {
                client.ouvrirMonEspace()
                Lecture(client.espaces(), false, System.currentTimeMillis())
            }) { liste, _ ->
                liste.forEach { e ->
                    Card(Modifier.fillMaxWidth().heightIn(min = 64.dp).clickable(role = Role.Button) { lieux = listOf(Lieu(e.id, e.libelle)) }.testTag("espace-${e.id}")) {
                        Column(Modifier.padding(16.dp)) {
                            Text(e.libelle, style = MaterialTheme.typography.titleMedium)
                            Text(
                                if (e.typeEspace == "personnel") "Personnel" else "${e.nbMembres} membre(s)",
                                color = MaterialTheme.colorScheme.onSurfaceVariant,
                            )
                        }
                    }
                }
            }
        } else {
            TextButton(onClick = { lieux = lieux.dropLast(1) }, modifier = Modifier.heightIn(min = 48.dp)) { Text("‹ Retour") }
            Titre(lieu.nom ?: lieu.libelle)
            DossierOuvert(
                modele,
                lieu,
                version,
                apres = { version++ },
                ouvrir = { id, nom -> lieux = lieux + lieu.copy(dossierId = id, nom = nom) },
                quitte = { lieux = emptyList(); version++ },
            )
        }
    }
}

@Composable
private fun DossierOuvert(
    modele: AppModele,
    lieu: Lieu,
    version: Int,
    apres: () -> Unit,
    ouvrir: (String, String) -> Unit,
    quitte: () -> Unit,
) {
    val client = modele.client!!
    val contexte = LocalContext.current
    val portee = rememberCoroutineScope()
    var occupe by remember { mutableStateOf(false) }
    var message by remember { mutableStateOf<String?>(null) }
    var erreur by remember { mutableStateOf<String?>(null) }
    var aEnregistrer by remember { mutableStateOf<FichierEspace?>(null) }
    var aPartager by remember { mutableStateOf<FichierEspace?>(null) }
    var aCommenter by remember { mutableStateOf<FichierEspace?>(null) }
    var nouveauDossier by remember { mutableStateOf(false) }
    var versions by remember { mutableStateOf<Pair<FichierEspace, Boolean>?>(null) }
    var numeroAEnregistrer by remember { mutableStateOf<Int?>(null) }
    var corbeille by remember { mutableStateOf(false) }
    var membres by remember { mutableStateOf(false) }
    var aJeter by remember { mutableStateOf<Pair<String, suspend () -> Unit>?>(null) }
    var note by remember { mutableStateOf<NoteEspace?>(null) }
    val adresses = LocalUriHandler.current

    /** Une action à la fois ; les erreurs du serveur sont dites telles quelles. */
    fun lancer(action: suspend () -> String) {
        if (occupe) return
        occupe = true
        message = null
        erreur = null
        portee.launch {
            try {
                message = action()
                apres()
            } catch (e: kotlinx.coroutines.CancellationException) {
                throw e
            } catch (e: ErreurApi.NonAuthentifie) {
                modele.sessionPerdue()
            } catch (e: ErreurApi.AppliTropAncienne) {
                MiseAJour.exiger(e.message)
            } catch (e: ErreurApi.HorsLigne) {
                erreur = "Pas de réseau : rien n'a été envoyé ni enregistré."
            } catch (e: Exception) {
                erreur = e.message ?: "L'action a échoué."
            } finally {
                occupe = false
            }
        }
    }

    val enregistrer = rememberLauncherForActivityResult(ActivityResultContracts.CreateDocument("*/*")) { uri ->
        val f = aEnregistrer
        val numero = numeroAEnregistrer
        aEnregistrer = null
        numeroAEnregistrer = null
        if (uri == null || f == null) return@rememberLauncherForActivityResult
        lancer {
            val (_, octets) = client.octetsFichierEspace(f.id, numero)
            withContext(Dispatchers.IO) { contexte.contentResolver.openOutputStream(uri)!!.use { it.write(octets) } }
            "« ${f.nom} » enregistré."
        }
    }
    val choisir = rememberLauncherForActivityResult(ActivityResultContracts.OpenDocument()) { uri ->
        if (uri == null) return@rememberLauncherForActivityResult
        lancer {
            val (nom, octets) = withContext(Dispatchers.IO) { lireFichier(contexte, uri) }
            Espaces.refus(nom, octets.size)?.let { throw IllegalStateException(it) }
            client.envoyerFichierEspace(lieu.espaceId, lieu.dossierId, nom, contexte.contentResolver.getType(uri), octets)
            "« $nom » envoyé. L'antivirus le vérifie avant qu'il soit visible des autres."
        }
    }

    // ET13 : plusieurs photos deviennent un seul PDF (la réécriture en JPEG retire aussi le lieu de prise de vue).
    val photos = rememberLauncherForActivityResult(ActivityResultContracts.PickMultipleVisualMedia(PdfPhotos.MAX)) { uris ->
        if (uris.isEmpty()) return@rememberLauncherForActivityResult
        lancer {
            val octets = withContext(Dispatchers.IO) { PdfPhotos.assembler(uris.map { photoPourPdf(contexte, it) }) }
            val nom = PdfPhotos.nom(LocalDateTime.now().format(DateTimeFormatter.ofPattern("yyyy-MM-dd HHmm")))
            Espaces.refus(nom, octets.size)?.let { throw IllegalStateException(it) }
            client.envoyerFichierEspace(lieu.espaceId, lieu.dossierId, nom, "application/pdf", octets)
            "« $nom » envoyé. L'antivirus le vérifie avant qu'il soit visible des autres."
        }
    }

    message?.let { Text(it, Modifier.testTag("espace-message")) }
    MessageErreur(erreur)
    if (occupe) Text("Un instant…")
    Chargeur("contenu-${lieu.espaceId}-${lieu.dossierId}-$version", modele::sessionPerdue, {
        Lecture(client.contenuEspace(lieu.espaceId, lieu.dossierId), false, System.currentTimeMillis())
    }) { c, _ ->
        if (c.peutEcrire) {
            Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                OutlinedButton(onClick = { choisir.launch(arrayOf("*/*")) }, enabled = !occupe, modifier = Modifier.heightIn(min = 48.dp).testTag("espace-envoyer")) { Text("Envoyer un fichier") }
                OutlinedButton(onClick = { nouveauDossier = true }, enabled = !occupe, modifier = Modifier.heightIn(min = 48.dp)) { Text("Nouveau dossier") }
            }
            OutlinedButton(onClick = { photos.launch(PickVisualMediaRequest(ActivityResultContracts.PickVisualMedia.ImageOnly)) }, enabled = !occupe, modifier = Modifier.heightIn(min = 48.dp).testTag("espace-photos")) { Text("Photos en un PDF") }
        }
        if (lieu.dossierId == null && c.role != null) {
            Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                TextButton(onClick = { membres = true }, modifier = Modifier.heightIn(min = 48.dp).testTag("espace-membres")) { Text("Membres") }
                TextButton(onClick = { corbeille = true }, modifier = Modifier.heightIn(min = 48.dp).testTag("espace-corbeille")) { Text("Corbeille") }
            }
        }
        if (c.dossiers.isEmpty() && c.elements.isEmpty()) Text("Dossier vide.", Modifier.testTag("espace-vide"))
        c.dossiers.forEach { d ->
            Card(Modifier.fillMaxWidth().heightIn(min = 56.dp).clickable(role = Role.Button) { ouvrir(d.id, d.nom) }) {
                Column(Modifier.padding(16.dp)) {
                    Text("${d.nom}/", style = MaterialTheme.typography.titleMedium)
                    Text("${d.nbElements} élément(s)", color = MaterialTheme.colorScheme.onSurfaceVariant)
                    if (c.peutEcrire) {
                        TextButton(onClick = {
                            aJeter = "${d.nom}/" to suspend { client.mettreDossierCorbeille(d.id) }
                        }, enabled = !occupe, modifier = Modifier.heightIn(min = 48.dp)) { Text("Mettre à la corbeille") }
                    }
                }
            }
        }
        c.elements.forEach { f ->
            Card(Modifier.fillMaxWidth().testTag("fichier-${f.id}")) {
                Column(Modifier.padding(16.dp)) {
                    Text(f.nom, style = MaterialTheme.typography.titleMedium)
                    Text(Espaces.detail(f), color = MaterialTheme.colorScheme.onSurfaceVariant)
                    if (f.estNote) {
                        Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                            TextButton(onClick = {
                                lancer {
                                    val n = client.noteEspace(f.id)
                                    if (n.nature == "lien") n.url?.let { adresses.openUri(it) } else note = n
                                    ""
                                }
                            }, enabled = !occupe, modifier = Modifier.heightIn(min = 48.dp).testTag("ouvrir-${f.id}")) { Text("Ouvrir") }
                            TextButton(onClick = { aCommenter = f }, modifier = Modifier.heightIn(min = 48.dp)) { Text("Commentaires") }
                            if (c.peutEcrire) {
                                TextButton(onClick = {
                                    aJeter = f.nom to suspend { client.mettreFichierCorbeille(f.id) }
                                }, enabled = !occupe, modifier = Modifier.heightIn(min = 48.dp)) { Text("Corbeille") }
                            }
                        }
                    } else if (f.etat != "analyse") {
                        Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                            TextButton(onClick = { aEnregistrer = f; enregistrer.launch(f.nom) }, enabled = !occupe, modifier = Modifier.heightIn(min = 48.dp)) { Text("Enregistrer") }
                            if (c.role != null) TextButton(onClick = { aPartager = f }, enabled = !occupe, modifier = Modifier.heightIn(min = 48.dp)) { Text("Partager") }
                        }
                        TextButton(onClick = { aCommenter = f }, modifier = Modifier.heightIn(min = 48.dp).testTag("commentaires-${f.id}")) { Text("Commentaires") }
                        Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                            TextButton(onClick = { versions = f to c.peutEcrire }, enabled = !occupe, modifier = Modifier.heightIn(min = 48.dp)) { Text("Versions") }
                            if (c.peutEcrire) {
                                TextButton(onClick = {
                                    aJeter = f.nom to suspend { client.mettreFichierCorbeille(f.id) }
                                }, enabled = !occupe, modifier = Modifier.heightIn(min = 48.dp)) { Text("Corbeille") }
                            }
                        }
                    }
                }
            }
        }
    }

    if (nouveauDossier) {
        var nom by remember { mutableStateOf("") }
        AlertDialog(
            onDismissRequest = { nouveauDossier = false },
            title = { Text("Nouveau dossier") },
            text = { OutlinedTextField(value = nom, onValueChange = { nom = it }, label = { Text("Nom") }, singleLine = true) },
            confirmButton = {
                TextButton(onClick = {
                    val n = nom.trim()
                    if (n.isNotEmpty()) {
                        nouveauDossier = false
                        lancer {
                            modele.cles.executer("espace-dossier:${lieu.espaceId}:${lieu.dossierId}:$n") { k -> client.creerDossierEspace(lieu.espaceId, lieu.dossierId, n, k) }
                            "Dossier créé."
                        }
                    }
                }) { Text("Créer") }
            },
            dismissButton = { TextButton(onClick = { nouveauDossier = false }) { Text("Annuler") } },
        )
    }
    note?.let { n ->
        AlertDialog(
            onDismissRequest = { note = null },
            title = { Text(n.nom) },
            text = { Column(Modifier.verticalScroll(rememberScrollState())) { Text(n.texte.orEmpty()) } },
            confirmButton = { TextButton(onClick = { note = null }) { Text("Fermer") } },
        )
    }
    aJeter?.let { (nom, action) ->
        AlertDialog(
            onDismissRequest = { aJeter = null },
            title = { Text("Mettre à la corbeille ?") },
            text = { Text("« $nom » pourra être restauré depuis la corbeille.") },
            confirmButton = {
                TextButton(onClick = {
                    aJeter = null
                    lancer { action(); "« $nom » est dans la corbeille." }
                }) { Text("Mettre à la corbeille") }
            },
            dismissButton = { TextButton(onClick = { aJeter = null }) { Text("Annuler") } },
        )
    }
    versions?.let { (f, peutEcrire) ->
        FenetreVersions(
            modele,
            f,
            peutEcrire,
            fermer = { versions = null },
            enregistrer = { v ->
                versions = null
                aEnregistrer = f
                numeroAEnregistrer = v.numero
                enregistrer.launch(f.nom)
            },
            restaurer = { v ->
                versions = null
                lancer {
                    client.restaurerVersionEspace(f.id, v.numero)
                    "La version ${v.numero} est de nouveau la version actuelle."
                }
            },
        )
    }
    if (corbeille) {
        FenetreCorbeille(modele, lieu.espaceId, version, fermer = { corbeille = false }) { l ->
            lancer {
                client.restaurerCorbeilleEspace(l)
                "« ${l.nom} » est restauré."
            }
        }
    }
    if (membres) {
        FenetreMembres(
            modele,
            lieu.espaceId,
            version,
            fermer = { membres = false },
            agir = { dit, action -> lancer { action(); dit } },
            quitter = {
                membres = false
                lancer {
                    client.quitterEspace(lieu.espaceId)
                    quitte()
                    "Vous avez quitté l'espace."
                }
            },
        )
    }
    aCommenter?.let { f -> FenetreCommentaires(modele, f.id, f.nom) { aCommenter = null } }
    aPartager?.let { f ->
        PartageFichier(modele, f, fermer = { aPartager = null }, partager = { c ->
            aPartager = null
            lancer {
                modele.cles.executer("espace-partage:${f.id}:${c.personneId}") { k -> client.partagerFichierEspace(f.id, c.personneId, "lecture", k) }
                "Partagé en lecture avec ${c.nomAffiche}."
            }
        })
    }
}

/** Recherche d'un collègue puis partage en lecture (un geste explicite : le nom choisi est confirmé). */
@Composable
private fun PartageFichier(modele: AppModele, f: FichierEspace, fermer: () -> Unit, partager: (CollegueEspace) -> Unit) {
    val client = modele.client!!
    val portee = rememberCoroutineScope()
    var recherche by remember { mutableStateOf("") }
    var trouves by remember { mutableStateOf<List<CollegueEspace>>(emptyList()) }
    var choisi by remember { mutableStateOf<CollegueEspace?>(null) }
    var erreur by remember { mutableStateOf<String?>(null) }
    AlertDialog(
        onDismissRequest = fermer,
        title = { Text("Partager « ${f.nom} »") },
        text = {
            Column(Modifier.verticalScroll(rememberScrollState()), verticalArrangement = Arrangement.spacedBy(8.dp)) {
                OutlinedTextField(value = recherche, onValueChange = { recherche = it; choisi = null }, label = { Text("Nom du collègue") }, singleLine = true)
                OutlinedButton(onClick = {
                    if (recherche.trim().length >= 2) portee.launch {
                        try {
                            trouves = client.colleguesEspace(recherche)
                            erreur = if (trouves.isEmpty()) "Aucun collègue trouvé." else null
                        } catch (e: kotlinx.coroutines.CancellationException) {
                            throw e
                        } catch (e: ErreurApi.NonAuthentifie) {
                            modele.sessionPerdue()
                        } catch (e: Exception) {
                            erreur = e.message ?: "Recherche impossible."
                        }
                    }
                }, modifier = Modifier.heightIn(min = 48.dp)) { Text("Chercher") }
                MessageErreur(erreur)
                trouves.forEach { c ->
                    TextButton(onClick = { choisi = c }, modifier = Modifier.heightIn(min = 48.dp)) {
                        Text((if (choisi?.personneId == c.personneId) "✓ " else "") + c.nomAffiche + (c.fonction?.let { " · $it" } ?: ""))
                    }
                }
            }
        },
        confirmButton = { TextButton(onClick = { choisi?.let(partager) }, enabled = choisi != null) { Text("Partager en lecture") } },
        dismissButton = { TextButton(onClick = fermer) { Text("Annuler") } },
    )
}

/** Nom affiché et octets d'un fichier choisi ; la lecture s'arrête au-delà du plafond. */
private fun lireFichier(contexte: Context, uri: Uri): Pair<String, ByteArray> {
    val nom = contexte.contentResolver.query(uri, arrayOf(OpenableColumns.DISPLAY_NAME), null, null, null)?.use {
        if (it.moveToFirst()) it.getString(0) else null
    } ?: "fichier"
    val octets = contexte.contentResolver.openInputStream(uri)!!.use { flux ->
        val sortie = java.io.ByteArrayOutputStream()
        val tampon = ByteArray(64 * 1024)
        while (true) {
            val n = flux.read(tampon)
            if (n < 0) break
            sortie.write(tampon, 0, n)
            if (sortie.size() > Espaces.TAILLE_MAX) throw IllegalStateException("Ce fichier dépasse 25 Mo : envoyez-le depuis le site.")
        }
        sortie.toByteArray()
    }
    return nom to octets
}

/** Écran du module (registre). */
val ecranEspaces = EcranDeclare(MODULE_ESPACES) { m, _, _ -> EcranEspaces(m) }

/** Photo réduite (grand côté 1600 points) et réencodée en JPEG ; `ImageDecoder` applique l'orientation. */
private fun photoPourPdf(contexte: Context, uri: Uri): PdfPhotos.Photo {
    val image = ImageDecoder.decodeBitmap(ImageDecoder.createSource(contexte.contentResolver, uri)) { decodeur, info, _ ->
        val grand = maxOf(info.size.width, info.size.height)
        if (grand > 1600) decodeur.setTargetSize(info.size.width * 1600 / grand, info.size.height * 1600 / grand)
        decodeur.allocator = ImageDecoder.ALLOCATOR_SOFTWARE
    }
    val jpeg = ByteArrayOutputStream().also { image.compress(Bitmap.CompressFormat.JPEG, 80, it) }.toByteArray()
    return PdfPhotos.Photo(jpeg, image.width, image.height).also { image.recycle() }
}
