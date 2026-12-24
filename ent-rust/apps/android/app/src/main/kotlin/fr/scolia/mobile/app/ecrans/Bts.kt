package fr.scolia.mobile.app.ecrans

import android.graphics.Bitmap
import androidx.compose.foundation.Image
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
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.asImageBitmap
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.unit.dp
import fr.scolia.mobile.app.AppModele
import fr.scolia.mobile.app.ui.Chargeur
import fr.scolia.mobile.app.ui.MessageErreur
import fr.scolia.mobile.app.ui.Titre
import fr.scolia.mobile.core.DossierBts
import fr.scolia.mobile.core.ErreurApi
import fr.scolia.mobile.core.Lecture
import fr.scolia.mobile.core.MonBts
import fr.scolia.mobile.core.attestationBtsPdf
import fr.scolia.mobile.core.monBts
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.withContext

/**
 * Mon BTS (socle 51, PBA3-b) : épreuves et modes, prochaines situations de CCF (sans note), crédits, attestations, stages.
 * Lecture seule ; le serveur juge tout ; aucun cache hors ligne.
 */
@Composable
fun EcranMonBts(modele: AppModele) {
    val client = modele.client!!
    var attestation by remember { mutableStateOf<String?>(null) }
    val ouverte = attestation
    Column(Modifier.verticalScroll(rememberScrollState()), verticalArrangement = Arrangement.spacedBy(8.dp)) {
        if (ouverte != null) {
            AttestationBts(modele, ouverte) { attestation = null }
        } else {
            Titre("Mon BTS")
            Chargeur("mon-bts", modele::sessionPerdue, {
                Lecture(client.monBts(), false, System.currentTimeMillis())
            }) { dossiers, _ ->
                if (dossiers.isEmpty()) Text("Pas de dossier d'examen BTS pour le moment.", Modifier.testTag("bts-vide"))
                dossiers.forEach { d -> CarteDossier(d) { attestation = it } }
            }
        }
    }
}

@Composable
private fun CarteDossier(d: DossierBts, ouvrir: (String) -> Unit) {
    Card(Modifier.fillMaxWidth().testTag("bts-${d.candidatId}")) {
        Column(Modifier.padding(16.dp), verticalArrangement = Arrangement.spacedBy(4.dp)) {
            Text(MonBts.titre(d), style = MaterialTheme.typography.titleMedium)
            Text(MonBts.sousTitre(d), color = MaterialTheme.colorScheme.onSurfaceVariant)
            Text("Mes épreuves", style = MaterialTheme.typography.titleSmall)
            d.modes.forEach { e -> Text("${e.epreuveCode} ${e.libelle} : ${MonBts.libelleMode(e.mode)}") }
            if (d.ccfAVenir.isNotEmpty()) {
                Text("Prochaines situations de CCF", style = MaterialTheme.typography.titleSmall)
                d.ccfAVenir.forEach { Text("${MonBts.moment(it.prevueLe)} : ${it.libelle}") }
            }
            Text(MonBts.libelleCredits(d.totalCredits), Modifier.testTag("bts-credits"), style = MaterialTheme.typography.titleSmall)
            d.credits.forEach { Text("${it.uniteCode} ${it.libelle} : ${if (it.acquis) "${it.credits} crédits" else "retiré"}") }
            if (d.benefices.isNotEmpty()) {
                Text("Notes conservées", style = MaterialTheme.typography.titleSmall)
                d.benefices.forEach {
                    Text("${it.epreuveCode} : ${MonBts.centiemes(it.noteCentiemes)} (session ${it.valableJusquSession})" + if (it.renonceLe != null) " · renoncée" else "")
                }
            }
            if (d.stages.isNotEmpty()) {
                Text("Stages prévus", style = MaterialTheme.typography.titleSmall)
                d.stages.forEach { Text("${it.libelle} : du ${MonBts.jour(it.du)} au ${MonBts.jour(it.au)}") }
            }
            d.attestations.forEach { a ->
                TextButton(onClick = { ouvrir(a.id) }, modifier = Modifier.heightIn(min = 48.dp).testTag("bts-attestation-${a.id}")) {
                    Text("Attestation du ${MonBts.jour(a.delivreeLe)} (${a.totalCredits} crédits)" + if (a.remplacee) " · remplacée" else "")
                }
            }
        }
    }
}

@Composable
private fun AttestationBts(modele: AppModele, id: String, retour: () -> Unit) {
    val client = modele.client!!
    val contexte = LocalContext.current
    val largeur = contexte.resources.displayMetrics.widthPixels
    var pages by remember { mutableStateOf<List<Bitmap>?>(null) }
    var erreur by remember { mutableStateOf<String?>(null) }
    LaunchedEffect(id) {
        try {
            val octets = client.attestationBtsPdf(id)
            pages = withContext(Dispatchers.IO) { rendre(contexte, octets, largeur) }
        } catch (e: ErreurApi.NonAuthentifie) {
            modele.sessionPerdue()
        } catch (e: kotlinx.coroutines.CancellationException) {
            throw e
        } catch (e: Exception) {
            erreur = e.message ?: "Attestation indisponible."
        }
    }
    TextButton(onClick = retour, modifier = Modifier.heightIn(min = 48.dp)) { Text("‹ Mon BTS") }
    Titre("Attestation de BTS")
    erreur?.let { MessageErreur(it) }
    pages?.forEach { p -> Image(p.asImageBitmap(), contentDescription = "Page de l'attestation", contentScale = ContentScale.FillWidth, modifier = Modifier.fillMaxWidth()) }
        ?: if (erreur == null) Text("Ouverture de l'attestation…") else Unit
}

/** Écran du module (registre). */
val ecranMonBts = EcranDeclare(MonBts.MODULE) { m, _, _ -> EcranMonBts(m) }
