package fr.scolia.mobile.app.ecrans

import android.graphics.Bitmap
import androidx.compose.foundation.Image
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.Button
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.OutlinedButton
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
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
import fr.scolia.mobile.app.ui.Titre
import fr.scolia.mobile.core.CoffreDocuments
import fr.scolia.mobile.core.ConventionsStage
import fr.scolia.mobile.core.Lecture
import fr.scolia.mobile.core.MaConvention
import fr.scolia.mobile.core.Profil
import fr.scolia.mobile.core.alerterStage
import fr.scolia.mobile.core.conventionStagePdf
import fr.scolia.mobile.core.mesConventionsStage
import fr.scolia.mobile.core.monLienConvention
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext

/**
 * Mes conventions de stage (élève, responsables) : où en est chaque signature, se faire renvoyer son lien personnel et
 * lire la convention en PDF dans l'appli. La signature se fait depuis le lien reçu par courriel.
 */
@Composable
fun EcranConventionsStage(modele: AppModele, estEleve: Boolean) {
    var ouvert by rememberSaveable { mutableStateOf<String?>(null) }
    val id = ouvert
    Column(Modifier.verticalScroll(rememberScrollState()), verticalArrangement = Arrangement.spacedBy(8.dp)) {
        if (id != null) {
            OutlinedButton({ ouvert = null }, Modifier.testTag("convention-retour")) { Text("Retour aux conventions") }
            PdfConvention(modele, id)
            return@Column
        }
        Titre("Conventions de stage")
        val client = modele.client!!
        Chargeur("conventions-stage", modele::sessionPerdue, {
            Lecture(client.mesConventionsStage(), false, System.currentTimeMillis())
        }) { liste, _ ->
            if (liste.isEmpty()) Text("Aucune convention de stage.", Modifier.testTag("conventions-vide"))
            liste.forEach { c ->
                CarteConvention(modele, c, estEleve) { ouvert = c.stageId }
                HorizontalDivider()
            }
        }
    }
}

@Composable
private fun CarteConvention(modele: AppModele, c: MaConvention, estEleve: Boolean, lire: () -> Unit) {
    val client = modele.client!!
    val portee = rememberCoroutineScope()
    var message by remember(c.stageId) { mutableStateOf<String?>(null) }
    var erreur by remember(c.stageId) { mutableStateOf<String?>(null) }
    var enCours by remember(c.stageId) { mutableStateOf(false) }
    Ligne(c.eleve, ConventionsStage.detail(c), modifier = Modifier.testTag("convention-${c.stageId}"))
    OutlinedButton(lire, Modifier.fillMaxWidth().testTag("convention-lire")) { Text("Lire la convention") }
    if (c.aSigner) {
        Button(
            onClick = {
                enCours = true
                erreur = null
                portee.launch {
                    try {
                        message = ConventionsStage.compteRendu(client.monLienConvention(c.stageId))
                    } catch (e: CancellationException) {
                        throw e
                    } catch (e: Exception) {
                        erreur = e.message
                    }
                    enCours = false
                }
            },
            enabled = !enCours,
            modifier = Modifier.fillMaxWidth().testTag("convention-lien"),
        ) { Text("Recevoir mon lien de signature") }
    }
    message?.let { Text(it, Modifier.testTag("convention-message")) }
    MessageErreur(erreur)
    if (c.etat == "signee") AlerteStage(modele, c.stageId, estEleve)
}

/** « J'ai un problème » : le référent est prévenu tout de suite. Rien n'est gardé sur l'appareil. */
@Composable
private fun AlerteStage(modele: AppModele, stageId: String, estEleve: Boolean) {
    val client = modele.client!!
    val portee = rememberCoroutineScope()
    var ouvert by remember(stageId) { mutableStateOf(false) }
    var type by remember(stageId) { mutableStateOf("aide") }
    var motif by remember(stageId) { mutableStateOf("") }
    var message by remember(stageId) { mutableStateOf<String?>(null) }
    var erreur by remember(stageId) { mutableStateOf<String?>(null) }
    var enCours by remember(stageId) { mutableStateOf(false) }
    OutlinedButton({ ouvert = !ouvert }, Modifier.fillMaxWidth().testTag("convention-probleme")) { Text("J'ai un problème") }
    if (!ouvert) return
    Text(ConventionsStage.URGENCE)
    ConventionsStage.motifsAlerte(estEleve).forEach { (code, libelle) ->
        OutlinedButton({ type = code }, Modifier.fillMaxWidth().testTag("probleme-$code")) {
            Text(if (type == code) "● $libelle" else libelle)
        }
    }
    OutlinedTextField(motif, { motif = it }, Modifier.fillMaxWidth().testTag("probleme-texte"), label = { Text("Ce qui se passe") })
    Button(
        onClick = {
            enCours = true
            erreur = null
            portee.launch {
                try {
                    client.alerterStage(stageId, type, motif)
                    message = "Votre message est parti."
                    motif = ""
                    ouvert = false
                } catch (e: CancellationException) {
                    throw e
                } catch (e: Exception) {
                    erreur = e.message
                }
                enCours = false
            }
        },
        enabled = !enCours && motif.isNotBlank(),
        modifier = Modifier.fillMaxWidth().testTag("probleme-envoyer"),
    ) { Text("Envoyer") }
    message?.let { Text(it) }
    MessageErreur(erreur)
}

/** La convention en PDF, rendue en mémoire : aucun partage ni copie durable. */
@Composable
private fun PdfConvention(modele: AppModele, id: String) {
    val client = modele.client!!
    val contexte = LocalContext.current
    val largeur = contexte.resources.displayMetrics.widthPixels
    var pages by remember(id) { mutableStateOf<List<Bitmap>?>(null) }
    var erreur by remember(id) { mutableStateOf<String?>(null) }
    LaunchedEffect(id) {
        try {
            val octets = client.conventionStagePdf(id)
            if (!CoffreDocuments.estPdf(octets)) erreur = "La convention ne peut pas être affichée."
            else pages = withContext(Dispatchers.IO) { rendre(contexte, octets, largeur) }
        } catch (e: CancellationException) {
            throw e
        } catch (e: Exception) {
            erreur = e.message ?: "La convention ne peut pas être affichée."
        }
    }
    MessageErreur(erreur)
    val p = pages
    if (p == null && erreur == null) Text("Ouverture de la convention…")
    p?.forEachIndexed { i, page ->
        Image(
            page.asImageBitmap(), contentDescription = "Page ${i + 1} sur ${p.size}", contentScale = ContentScale.FillWidth,
            modifier = Modifier.fillMaxWidth().testTag("convention-page-$i"),
        )
    }
}

val ecranConventionsStage = EcranDeclare(ConventionsStage.MODULE) { m, c, _ -> EcranConventionsStage(m, c.espace.profil == Profil.ELEVE) }
