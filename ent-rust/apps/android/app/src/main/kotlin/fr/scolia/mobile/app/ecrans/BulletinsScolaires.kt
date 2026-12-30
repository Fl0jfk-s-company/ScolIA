package fr.scolia.mobile.app.ecrans

import androidx.compose.ui.semantics.Role
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import android.graphics.Bitmap
import androidx.compose.foundation.Image
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.Button
import androidx.compose.material3.FilterChip
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.TextButton
import androidx.compose.runtime.rememberCoroutineScope
import kotlinx.coroutines.launch
import fr.scolia.mobile.core.demandesBulletin
import fr.scolia.mobile.core.demanderExplication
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
import fr.scolia.mobile.app.ui.DIALOGUE_SECURISE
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
import fr.scolia.mobile.core.livretFamille
import fr.scolia.mobile.core.livretFamillePdf
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.withContext

/**
 * Bulletins scolaires de l'enfant (socle 23), en lecture seule : les versions publiées, puis le bulletin figé (moyennes,
 * appréciations, avis du conseil) et le PDF dans l'appli. Une demande d'explication peut être posée (et sa réponse lue). Rien en cache hors ligne.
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
        if (eleveId != null) ListeBulletins(modele, eleveId, null) { ouvert = it } else AvecEnfants(modele, "notes") { enfant -> ListeBulletins(modele, enfant.id, enfant.prenom) { ouvert = it } }
    }
}

@Composable
private fun ListeBulletins(modele: AppModele, eleveId: String, prenom: String?, ouvrir: (String) -> Unit) {
    val client = modele.client!!
    SectionAppelEcoleFamille(modele, eleveId)
    Chargeur("bulletins-$eleveId", modele::sessionPerdue, {
        Lecture(BulletinsScolaires.ordonner(client.bulletinsEleve(eleveId)), false, System.currentTimeMillis())
    }) { bulletins, _ ->
        if (bulletins.isEmpty()) Text("Aucun bulletin publié" + (prenom?.let { " pour $it" } ?: "") + ".", Modifier.testTag("bulletins-vide"))
        bulletins.forEach { b ->
            Ligne(
                BulletinsScolaires.titre(b), BulletinsScolaires.detail(b),
                modifier = Modifier.clickable(role = Role.Button) { ouvrir(b.id) }.testTag("bulletin-${b.id}"),
            )
            HorizontalDivider()
        }
    }
    LivretPremierDegre(modele, eleveId)
    PhotosFamille(modele, eleveId)
}

/** Livret du premier degré : la section n'apparaît que s'il y a une période validée. */
@Composable
private fun LivretPremierDegre(modele: AppModele, eleveId: String) {
    val client = modele.client!!
    Chargeur("livret-$eleveId", modele::sessionPerdue, {
        Lecture(client.livretFamille(eleveId), false, System.currentTimeMillis())
    }) { periodes, _ ->
        if (periodes.isNotEmpty()) {
            Titre("Livret scolaire")
            PdfDocument(modele, "livret-pdf-$eleveId", "livret-fichier", "Voir le livret en PDF") { client.livretFamillePdf(eleveId) }
        }
        periodes.forEach { p ->
            Text("${p.periode} · ${p.annee}", style = MaterialTheme.typography.titleSmall, modifier = Modifier.testTag("livret-periode"))
            p.domaines.forEach { d -> Ligne(d.domaine, d.maitrise, modifier = Modifier.testTag("livret-ligne")) }
            p.appreciation?.takeIf { it.isNotBlank() }?.let { Text(it) }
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
                Ligne(BulletinsScolaires.matiere(l), BulletinsScolaires.ligne(l, d.contenu.presentation), modifier = Modifier.testTag("bulletin-ligne"))
                BulletinsScolaires.travaille(l)?.let {
                    Text(it, style = MaterialTheme.typography.bodySmall, color = MaterialTheme.colorScheme.onSurfaceVariant)
                }
                l.appreciation?.trim()?.takeIf { it.isNotEmpty() }?.let {
                    Text(it, style = MaterialTheme.typography.bodySmall, color = MaterialTheme.colorScheme.onSurfaceVariant)
                }
                HorizontalDivider()
            }
        }
        PdfBulletin(modele, id)
        DemandesBulletin(modele, id)
    }
}

/** Le bulletin en PDF, affiché dans l'appli (rendu en mémoire, aucun partage ni copie durable) sur un geste explicite. */
@Composable
private fun PdfBulletin(modele: AppModele, id: String) {
    val client = modele.client!!
    PdfDocument(modele, "bulletin-$id", "bulletin", "Voir le bulletin en PDF") { client.bulletinPdf(id) }
}

/** Un PDF servi par l'ENT, affiché dans l'appli (rendu en mémoire, aucun partage ni copie durable) sur un geste explicite. */
@Composable
private fun PdfDocument(modele: AppModele, cle: String, tag: String, bouton: String, charger: suspend () -> ByteArray) {
    val contexte = LocalContext.current
    val largeur = contexte.resources.displayMetrics.widthPixels
    var demande by remember(cle) { mutableStateOf(false) }
    var pages by remember(cle) { mutableStateOf<List<Bitmap>?>(null) }
    var erreur by remember(cle) { mutableStateOf<String?>(null) }
    if (!demande) {
        Button(onClick = { demande = true }, modifier = Modifier.fillMaxWidth().testTag("$tag-pdf")) { Text(bouton) }
        return
    }
    LaunchedEffect(cle) {
        try {
            val octets = charger()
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
    if (p == null && erreur == null) Text("Ouverture du document…")
    p?.forEachIndexed { i, page ->
        Image(
            page.asImageBitmap(), contentDescription = "Page ${i + 1} sur ${p.size}", contentScale = ContentScale.FillWidth,
            modifier = Modifier.fillMaxWidth().testTag("$tag-page-$i"),
        )
    }
}

/** Écran du module (registre). */
val ecranBulletins = EcranDeclare(MODULE_BULLETINS) { m, c, _ -> EcranBulletins(m, c.me.eleveId) }

/** Mes demandes d'explication sur ce bulletin, leurs réponses, et le formulaire pour en poser une (avec confirmation). */
@Composable
private fun DemandesBulletin(modele: AppModele, id: String) {
    val client = modele.client!!
    Titre("Une question sur ce bulletin ?")
    Chargeur("bulletin-demandes-$id", modele::sessionPerdue, {
        Lecture(client.demandesBulletin(id), false, System.currentTimeMillis())
    }) { demandes, recharger ->
        demandes.forEach { d ->
            Ligne(BulletinsScolaires.intitule(d), BulletinsScolaires.etat(d), modifier = Modifier.testTag("demande-${d.id}"))
            Text(d.message, style = MaterialTheme.typography.bodySmall, color = MaterialTheme.colorScheme.onSurfaceVariant)
            d.reponse?.takeIf { it.isNotBlank() }?.let { Text("Réponse : $it", Modifier.testTag("demande-reponse-${d.id}")) }
            HorizontalDivider()
        }
        FormulaireDemande(modele, id, recharger)
    }
}

@Composable
private fun FormulaireDemande(modele: AppModele, id: String, recharger: () -> Unit) {
    val client = modele.client!!
    var cible by rememberSaveable(id) { mutableStateOf("appreciation") }
    var matiere by rememberSaveable(id) { mutableStateOf("") }
    var message by rememberSaveable(id) { mutableStateOf("") }
    var confirmer by remember { mutableStateOf(false) }
    var envoi by remember { mutableStateOf(false) }
    var erreur by remember { mutableStateOf<String?>(null) }
    val portee = rememberCoroutineScope()
    val corps = BulletinsScolaires.composer(cible, matiere, message)
    Column(verticalArrangement = Arrangement.spacedBy(4.dp)) {
        BulletinsScolaires.CIBLES.forEach { (k, libelle) ->
            FilterChip(selected = cible == k, onClick = { cible = k }, label = { Text(libelle) }, modifier = Modifier.testTag("demande-cible-$k"))
        }
    }
    OutlinedTextField(
        matiere, { matiere = it.take(BulletinsScolaires.LONGUEUR_MATIERE) }, Modifier.fillMaxWidth().testTag("demande-matiere"),
        label = { Text("Matière (facultatif)") }, singleLine = true,
    )
    OutlinedTextField(
        message, { message = it.take(BulletinsScolaires.LONGUEUR_MESSAGE) }, Modifier.fillMaxWidth().testTag("demande-message"),
        label = { Text("Votre question") }, supportingText = { Text(BulletinsScolaires.MENTION_SANTE) }, minLines = 3,
    )
    MessageErreur(erreur)
    Button(
        onClick = { confirmer = true }, enabled = corps != null && !envoi,
        modifier = Modifier.fillMaxWidth().testTag("demande-envoyer"),
    ) { Text("Envoyer la demande") }
    val c = corps
    if (confirmer && c != null) {
        AlertDialog(
            properties = DIALOGUE_SECURISE,
            onDismissRequest = { if (!envoi) confirmer = false },
            title = { Text("Envoyer cette demande ?") },
            text = { Text("Elle sera lue par l'établissement, qui vous répondra ici.") },
            confirmButton = {
                TextButton(enabled = !envoi, modifier = Modifier.testTag("demande-confirmer"), onClick = {
                    envoi = true
                    portee.launch {
                        erreur = null
                        try {
                            modele.cles.executer("bulletin-demande:$id:${c.cible}:${c.message.hashCode()}") { k -> client.demanderExplication(id, c, k) }
                            message = ""
                            matiere = ""
                            recharger()
                        } catch (e: ErreurApi.NonAuthentifie) {
                            modele.sessionPerdue()
                        } catch (e: ErreurApi.AppliTropAncienne) {
                            MiseAJour.exiger(e.message)
                        } catch (e: kotlinx.coroutines.CancellationException) {
                            throw e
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
