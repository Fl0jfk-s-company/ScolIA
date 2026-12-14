package fr.scolia.mobile.app.ecrans

import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import android.graphics.Bitmap
import androidx.compose.foundation.Image
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.material3.Button
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedButton
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.remember
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.asImageBitmap
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.unit.dp
import fr.scolia.mobile.app.AppModele
import fr.scolia.mobile.app.ui.Chargeur
import fr.scolia.mobile.app.ui.Ligne
import fr.scolia.mobile.app.ui.MessageErreur
import fr.scolia.mobile.app.ui.MiseAJour
import fr.scolia.mobile.app.ui.Titre
import fr.scolia.mobile.core.BulletinsScolaires
import fr.scolia.mobile.core.CoffreDocuments
import fr.scolia.mobile.core.ErreurApi
import fr.scolia.mobile.core.Lecture
import fr.scolia.mobile.core.MODULE_BULLETINS
import fr.scolia.mobile.core.bulletinsEleve
import fr.scolia.mobile.core.bulletinPdf
import fr.scolia.mobile.core.detailBulletin
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.withContext

/**
 * Bulletins scolaires de l'enfant (socle 23), en lecture seule : les versions publiées, puis le bulletin figé (moyennes,
 * appréciations, avis du conseil) et le PDF dans l'appli. La demande d'explication se fait sur le web. Rien en cache hors ligne.
 */
@Composable
fun EcranBulletins(modele: AppModele, eleveId: String? = null) {
    var ouvert by rememberSaveable { mutableStateOf<String?>(null) }
    val id = ouvert
    if (id != null) {
        DetailBulletinEcran(modele, id) { ouvert = null }
        return
    }
    Column(Modifier.verticalScroll(rememberScrollState()), verticalArrangement = Arrangement.spacedBy(8.dp)) {
        Titre("Bulletins")
        // Un compte élève lit ses propres bulletins ; une famille choisit l'enfant. Le serveur juge dans les deux cas.
        if (eleveId != null) ListeBulletins(modele, eleveId, null) { ouvert = it } else AvecEnfants(modele) { enfant -> ListeBulletins(modele, enfant.id, enfant.prenom) { ouvert = it } }
        Text(BulletinsScolaires.MENTION_WEB, color = MaterialTheme.colorScheme.onSurfaceVariant)
    }
}

@Composable
private fun ListeBulletins(modele: AppModele, eleveId: String, prenom: String?, ouvrir: (String) -> Unit) {
    val client = modele.client!!
    Chargeur("bulletins-$eleveId", modele::sessionPerdue, {
        Lecture(BulletinsScolaires.ordonner(client.bulletinsEleve(eleveId)), false, System.currentTimeMillis())
    }) { bulletins, _ ->
        if (bulletins.isEmpty()) Text("Aucun bulletin publié" + (prenom?.let { " pour $it" } ?: "") + ".", Modifier.testTag("bulletins-vide"))
        bulletins.forEach { b ->
            Ligne(
                BulletinsScolaires.titre(b), BulletinsScolaires.detail(b),
                modifier = Modifier.clickable { ouvrir(b.id) }.testTag("bulletin-${b.id}"),
            )
            HorizontalDivider()
        }
    }
}

@Composable
private fun DetailBulletinEcran(modele: AppModele, id: String, retour: () -> Unit) {
    val client = modele.client!!
    Column(Modifier.verticalScroll(rememberScrollState()), verticalArrangement = Arrangement.spacedBy(8.dp)) {
        OutlinedButton(retour, Modifier.testTag("bulletin-retour")) { Text("Retour aux bulletins") }
        Chargeur("bulletin-detail-$id", modele::sessionPerdue, {
            Lecture(client.detailBulletin(id), false, System.currentTimeMillis())
        }) { d, _ ->
            Titre("${d.contenu.periodeLibelle} · ${d.contenu.elevePrenom}")
            Text(d.contenu.classe, color = MaterialTheme.colorScheme.onSurfaceVariant)
            BulletinsScolaires.synthese(d.contenu).forEach { Text(it, Modifier.testTag("bulletin-synthese")) }
            d.contenu.lignes.forEach { l ->
                Ligne(l.matiere, BulletinsScolaires.ligne(l), modifier = Modifier.testTag("bulletin-ligne"))
                l.appreciation?.trim()?.takeIf { it.isNotEmpty() }?.let {
                    Text(it, style = MaterialTheme.typography.bodySmall, color = MaterialTheme.colorScheme.onSurfaceVariant)
                }
                HorizontalDivider()
            }
        }
        PdfBulletin(modele, id)
        Text(BulletinsScolaires.MENTION_WEB, color = MaterialTheme.colorScheme.onSurfaceVariant)
    }
}

/** Le bulletin en PDF, affiché dans l'appli (rendu en mémoire, aucun partage ni copie durable) sur un geste explicite. */
@Composable
private fun PdfBulletin(modele: AppModele, id: String) {
    val client = modele.client!!
    val contexte = LocalContext.current
    val largeur = contexte.resources.displayMetrics.widthPixels
    var demande by remember(id) { mutableStateOf(false) }
    var pages by remember(id) { mutableStateOf<List<Bitmap>?>(null) }
    var erreur by remember(id) { mutableStateOf<String?>(null) }
    if (!demande) {
        Button(onClick = { demande = true }, modifier = Modifier.fillMaxWidth().testTag("bulletin-pdf")) { Text("Voir le bulletin en PDF") }
        return
    }
    LaunchedEffect(id) {
        try {
            val octets = client.bulletinPdf(id)
            if (!CoffreDocuments.estPdf(octets)) erreur = BulletinsScolaires.MESSAGE_PDF_ILLISIBLE
            else pages = withContext(Dispatchers.IO) { rendre(contexte, octets, largeur) }
        } catch (e: ErreurApi.NonAuthentifie) {
            modele.sessionPerdue()
        } catch (e: ErreurApi.AppliTropAncienne) {
            MiseAJour.exiger(e.message)
        } catch (e: kotlinx.coroutines.CancellationException) {
            throw e
        } catch (e: Exception) {
            erreur = e.message ?: BulletinsScolaires.MESSAGE_PDF_ILLISIBLE
        }
    }
    MessageErreur(erreur)
    val p = pages
    if (p == null && erreur == null) Text("Ouverture du bulletin…")
    p?.forEachIndexed { i, page ->
        Image(
            page.asImageBitmap(), contentDescription = "Page ${i + 1} sur ${p.size}", contentScale = ContentScale.FillWidth,
            modifier = Modifier.fillMaxWidth().testTag("bulletin-page-$i"),
        )
    }
}

/** Écran du module (registre). */
val ecranBulletins = EcranDeclare(MODULE_BULLETINS) { m, c, _ -> EcranBulletins(m, c.me.eleveId) }
