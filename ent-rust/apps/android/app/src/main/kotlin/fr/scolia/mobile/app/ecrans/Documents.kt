package fr.scolia.mobile.app.ecrans

import android.content.Context
import android.graphics.Bitmap
import android.graphics.Color
import android.graphics.pdf.PdfRenderer
import android.os.ParcelFileDescriptor
import androidx.compose.foundation.Image
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.Card
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.asImageBitmap
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.unit.dp
import fr.scolia.mobile.core.MODULE_DOCUMENTS
import fr.scolia.mobile.app.AppModele
import fr.scolia.mobile.app.ui.Chargeur
import fr.scolia.mobile.app.ui.MessageErreur
import fr.scolia.mobile.app.ui.MiseAJour
import fr.scolia.mobile.app.ui.Titre
import fr.scolia.mobile.core.CoffreDocuments
import fr.scolia.mobile.core.ErreurApi
import fr.scolia.mobile.core.LigneCoffre
import fr.scolia.mobile.core.Lecture
import fr.scolia.mobile.core.coffre
import fr.scolia.mobile.core.ouvrirDocument
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.withContext
import java.io.File

/**
 * Coffre de documents de la famille (socle 7) : la liste des documents reçus, puis l'affichage du PDF **dans l'appli**
 * (rendu page par page en mémoire ; le fichier temporaire est supprimé aussitôt, aucun partage ni copie durable).
 * L'ouverture pose l'accusé de première ouverture : elle ne se fait que sur un geste explicite. Rien en cache hors ligne.
 */
@Composable
fun EcranDocuments(modele: AppModele) {
    val client = modele.client!!
    var ouvert by remember { mutableStateOf<LigneCoffre?>(null) }
    var version by remember { mutableIntStateOf(0) }
    val courant = ouvert
    if (courant != null) {
        VisionneuseDocument(modele, courant, retour = { ouvert = null; version++ })
        return
    }
    Column(Modifier.verticalScroll(rememberScrollState()), verticalArrangement = Arrangement.spacedBy(8.dp)) {
        Titre("Documents")
        SectionASigner(modele, parapheur = false)
        SectionPiecesDossier(modele)
        Chargeur("coffre-$version", modele::sessionPerdue, {
            val enfants = runCatching { client.mesEnfants() }.getOrDefault(emptyList())
            Lecture(CoffreDocuments.ordonner(client.coffre()) to enfants, false, System.currentTimeMillis())
        }) { (docs, enfants), _ ->
            val n = CoffreDocuments.aOuvrir(docs)
            if (n > 0) Text("$n document${if (n > 1) "s" else ""} à ouvrir.", Modifier.testTag("documents-a-ouvrir"), color = MaterialTheme.colorScheme.error)
            if (docs.isEmpty()) Text("Aucun document pour le moment.", Modifier.testTag("documents-vide"))
            docs.forEach { d ->
                Card(Modifier.fillMaxWidth().heightIn(min = 72.dp).clickable(role = Role.Button) { ouvert = d }.testTag("document-${d.miseADispositionId}")) {
                    Column(Modifier.padding(16.dp), verticalArrangement = Arrangement.spacedBy(2.dp)) {
                        Text(CoffreDocuments.titre(d), style = MaterialTheme.typography.titleMedium)
                        val e = CoffreDocuments.enfant(d, enfants)
                        Text(listOfNotNull(e, CoffreDocuments.detail(d)).joinToString(" · "), color = MaterialTheme.colorScheme.onSurfaceVariant)
                    }
                }
            }
            if (docs.isNotEmpty()) Text(CoffreDocuments.MENTION_OUVERTURE, color = MaterialTheme.colorScheme.onSurfaceVariant)
        }
    }
}

private sealed interface Etat {
    data object Chargement : Etat
    data class Pret(val pages: List<Bitmap>) : Etat
    data class Echec(val message: String) : Etat
}

@Composable
private fun VisionneuseDocument(modele: AppModele, doc: LigneCoffre, retour: () -> Unit) {
    val client = modele.client!!
    val contexte = LocalContext.current
    val largeur = contexte.resources.displayMetrics.widthPixels
    var etat by remember { mutableStateOf<Etat>(Etat.Chargement) }
    LaunchedEffect(doc.miseADispositionId) {
        etat = try {
            val octets = client.ouvrirDocument(doc.miseADispositionId)
            if (!CoffreDocuments.estPdf(octets)) Etat.Echec(CoffreDocuments.MESSAGE_ILLISIBLE)
            else Etat.Pret(withContext(Dispatchers.IO) { rendre(contexte, octets, largeur) })
        } catch (e: ErreurApi.NonAuthentifie) {
            modele.sessionPerdue()
            Etat.Chargement
        } catch (e: ErreurApi.AppliTropAncienne) {
            MiseAJour.exiger(e.message)
            Etat.Echec(e.message ?: "Mise à jour requise.")
        } catch (e: kotlinx.coroutines.CancellationException) {
            throw e
        } catch (e: ErreurApi.HorsLigne) {
            Etat.Echec("Connexion impossible : le document n'a pas pu être ouvert.")
        } catch (e: ErreurApi.Introuvable) {
            Etat.Echec("Ce document n'est plus disponible.")
        } catch (e: Exception) {
            Etat.Echec(e.message ?: CoffreDocuments.MESSAGE_ILLISIBLE)
        }
    }
    Column(Modifier.verticalScroll(rememberScrollState()), verticalArrangement = Arrangement.spacedBy(8.dp)) {
        TextButton(onClick = retour, modifier = Modifier.heightIn(min = 48.dp)) { Text("‹ Documents") }
        Titre(CoffreDocuments.titre(doc))
        when (val e = etat) {
            Etat.Chargement -> Text("Ouverture du document…")
            is Etat.Echec -> MessageErreur(e.message)
            is Etat.Pret -> e.pages.forEachIndexed { i, p ->
                Image(
                    p.asImageBitmap(), contentDescription = null, contentScale = ContentScale.FillWidth,
                    modifier = Modifier.fillMaxWidth().semantics { contentDescription = "Page ${i + 1} sur ${e.pages.size}" }.testTag("document-page-$i"),
                )
            }
        }
    }
}

private const val PAGES_MAX = 40

/** Rendu en mémoire : le fichier temporaire (exigé par `PdfRenderer`) vit dans le cache privé et est supprimé aussitôt lu. */
internal fun rendre(contexte: Context, octets: ByteArray, largeur: Int): List<Bitmap> {
    val f = File.createTempFile("coffre", ".pdf", contexte.cacheDir)
    try {
        f.writeBytes(octets)
        return ParcelFileDescriptor.open(f, ParcelFileDescriptor.MODE_READ_ONLY).use { fd ->
            PdfRenderer(fd).use { r ->
                (0 until minOf(r.pageCount, PAGES_MAX)).map { i ->
                    r.openPage(i).use { p ->
                        val h = (largeur.toFloat() * p.height / p.width).toInt().coerceAtLeast(1)
                        val b = Bitmap.createBitmap(largeur, h, Bitmap.Config.ARGB_8888)
                        b.eraseColor(Color.WHITE)
                        p.render(b, null, null, PdfRenderer.Page.RENDER_MODE_FOR_DISPLAY)
                        b
                    }
                }
            }
        }
    } finally {
        f.delete()
    }
}

/** Écran du module (registre). */
val ecranDocuments = EcranDeclare(MODULE_DOCUMENTS) { m, _, _ -> EcranDocuments(m) }
