package fr.scolia.mobile.app.ecrans

import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.Button
import androidx.compose.material3.Card
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedButton
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.semantics.LiveRegionMode
import androidx.compose.ui.semantics.liveRegion
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.unit.dp
import com.journeyapps.barcodescanner.ScanContract
import com.journeyapps.barcodescanner.ScanOptions
import fr.scolia.mobile.app.AppModele
import fr.scolia.mobile.app.ui.Ligne
import fr.scolia.mobile.app.ui.MessageErreur
import fr.scolia.mobile.app.ui.MiseAJour
import fr.scolia.mobile.app.ui.Titre
import fr.scolia.mobile.core.CarteRetrait
import fr.scolia.mobile.core.CarteVerifiee
import fr.scolia.mobile.core.ErreurApi
import fr.scolia.mobile.core.verifierCarteRetrait
import kotlinx.coroutines.launch

/**
 * Accueil : vérifier une carte de retrait (scan du QR code ou saisie). Code et réponse en mémoire seulement ; chaque
 * vérification interroge le serveur (verdict du jour, consultation tracée).
 */
@Composable
fun EcranCarteRetrait(modele: AppModele, fermer: () -> Unit) {
    val client = modele.client!!
    var saisie by remember { mutableStateOf("") }
    var resultat by remember { mutableStateOf<CarteVerifiee?>(null) }
    var erreur by remember { mutableStateOf<String?>(null) }
    var envoi by remember { mutableStateOf(false) }
    val portee = rememberCoroutineScope()

    fun verifier(brut: String) {
        if (envoi) return
        resultat = null
        erreur = null
        val code = CarteRetrait.normaliser(brut)
        if (code == null) {
            erreur = CarteRetrait.MESSAGE_FORMAT
            return
        }
        envoi = true
        portee.launch {
            try {
                resultat = client.verifierCarteRetrait(code)
                saisie = ""
            } catch (x: kotlinx.coroutines.CancellationException) {
                throw x
            } catch (x: ErreurApi.NonAuthentifie) {
                modele.sessionPerdue()
            } catch (x: ErreurApi.AppliTropAncienne) {
                MiseAJour.exiger(x.message)
            } catch (x: ErreurApi.HorsLigne) {
                erreur = "Pas de réseau : la carte n'est pas vérifiée."
            } catch (x: Exception) {
                // Carte inconnue, expirée ou révoquée : message du serveur tel quel.
                erreur = x.message
            } finally {
                envoi = false
            }
        }
    }

    val scanner = rememberLauncherForActivityResult(ScanContract()) { r -> r.contents?.let { verifier(it) } }

    Column(Modifier.verticalScroll(rememberScrollState()), verticalArrangement = Arrangement.spacedBy(8.dp)) {
        Titre("Vérifier une carte de retrait")
        Button(
            onClick = { scanner.launch(ScanOptions().setDesiredBarcodeFormats(ScanOptions.QR_CODE).setPrompt("Visez le QR code de la carte").setBeepEnabled(false)) },
            enabled = !envoi,
            modifier = Modifier.fillMaxWidth().heightIn(min = 48.dp).testTag("carte-scanner"),
        ) { Text("Scanner la carte") }
        OutlinedTextField(
            saisie, { saisie = it },
            label = { Text("Ou saisir le code de la carte") },
            singleLine = true,
            modifier = Modifier.fillMaxWidth().testTag("carte-code"),
        )
        OutlinedButton(onClick = { verifier(saisie) }, enabled = !envoi && saisie.isNotBlank(), modifier = Modifier.fillMaxWidth().heightIn(min = 48.dp).testTag("carte-verifier")) { Text("Vérifier") }
        MessageErreur(erreur)
        resultat?.let { c ->
            Card(Modifier.fillMaxWidth().semantics { liveRegion = LiveRegionMode.Polite }.testTag("carte-verdict")) {
                Text(
                    CarteRetrait.libelleVerdict(c.verdict),
                    Modifier.padding(16.dp),
                    style = MaterialTheme.typography.titleMedium,
                    color = if (CarteRetrait.autorisee(c)) MaterialTheme.colorScheme.onSurface else MaterialTheme.colorScheme.error,
                )
            }
            Ligne("${c.elevePrenom} ${c.eleveNom}", c.classe)
            Ligne("${c.personnePrenom} ${c.personneNom}", c.relation)
            CarteRetrait.alertes(c).forEach { Text(it) }
            if (CarteRetrait.autorisee(c)) Text(CarteRetrait.MESSAGE_PIECE, style = MaterialTheme.typography.bodySmall)
        }
        OutlinedButton(onClick = fermer, modifier = Modifier.fillMaxWidth().heightIn(min = 48.dp)) { Text("Retour") }
    }
}
