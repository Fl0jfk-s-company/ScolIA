package fr.scolia.mobile.app.ecrans

import androidx.activity.compose.BackHandler
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.Button
import androidx.compose.material3.HorizontalDivider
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
import fr.scolia.mobile.app.ui.Chargeur
import fr.scolia.mobile.app.ui.Ligne
import fr.scolia.mobile.app.ui.MiseAJour
import fr.scolia.mobile.app.ui.Titre
import fr.scolia.mobile.core.BilanRecolementCdi
import fr.scolia.mobile.core.ErreurApi
import fr.scolia.mobile.core.Lecture
import fr.scolia.mobile.core.LigneRecolementCdi
import fr.scolia.mobile.core.RecolementCdi
import fr.scolia.mobile.core.RecolementCdiRegles
import fr.scolia.mobile.core.bilanRecolementCdi
import fr.scolia.mobile.core.recolementsCdi
import fr.scolia.mobile.core.scannerRecolementCdi
import kotlinx.coroutines.launch

/** Déclaration de l'écran « Inventaire du CDI » (une ligne dans [RegistreEcrans]). */
val ecranCdiRecolement = EcranDeclare(RecolementCdiRegles.MODULE) { m, _, _ -> EcranCdiRecolement(m) }

/** Récolement au scanner (socle 45, BIB9). Ouvrir et clore une campagne : web. Il faut le réseau pour chaque scan. */
@Composable
fun EcranCdiRecolement(modele: AppModele) {
    val client = modele.client!!
    var campagne by remember { mutableStateOf<RecolementCdi?>(null) }
    Column(Modifier.verticalScroll(rememberScrollState()), verticalArrangement = Arrangement.spacedBy(8.dp)) {
        Titre("Inventaire du CDI")
        val c = campagne
        if (c == null) {
            Chargeur("recolements", modele::sessionPerdue, { Lecture(client.recolementsCdi(), false, System.currentTimeMillis()) }) { l, _ ->
                val ouvertes = RecolementCdiRegles.ouvertes(l)
                if (ouvertes.isEmpty()) Text("Aucune campagne ouverte. Elle s'ouvre sur le web.")
                ouvertes.forEach { x ->
                    OutlinedButton(onClick = { campagne = x }, modifier = Modifier.fillMaxWidth().heightIn(min = 48.dp).testTag("campagne-${x.id}")) {
                        Text("${x.libelle} (${x.scannes} scannés)")
                    }
                }
            }
        } else {
            ScanCampagne(modele, c) { campagne = null }
        }
    }
}

@Composable
private fun ScanCampagne(modele: AppModele, depart: RecolementCdi, retour: () -> Unit) {
    var campagne by remember(depart.id) { mutableStateOf(depart) }
    var saisie by remember { mutableStateOf("") }
    var info by remember { mutableStateOf<String?>(null) }
    var erreur by remember { mutableStateOf<String?>(null) }
    var bilan by remember { mutableStateOf<BilanRecolementCdi?>(null) }
    var occupe by remember { mutableStateOf(false) }
    val portee = rememberCoroutineScope()
    BackHandler(onBack = retour)

    fun agir(travail: suspend () -> Unit) {
        occupe = true
        info = null
        erreur = null
        portee.launch {
            try {
                travail()
            } catch (e: ErreurApi.NonAuthentifie) {
                modele.sessionPerdue()
            } catch (e: ErreurApi.AppliTropAncienne) {
                MiseAJour.exiger(e.message)
            } catch (e: kotlinx.coroutines.CancellationException) {
                throw e
            } catch (e: Exception) {
                erreur = e.message ?: "L'opération n'a pas abouti."
            } finally {
                occupe = false
            }
        }
    }

    fun traiter(lu: String) {
        val code = RecolementCdiRegles.code(lu)
        if (code == null) {
            erreur = "Code illisible : recommencez ou saisissez-le à la main."
            return
        }
        agir {
            campagne = modele.cles.executer(RecolementCdiRegles.intentionScan(campagne.id, code)) { k -> modele.client!!.scannerRecolementCdi(campagne.id, code, k) }
            bilan = null
            info = "Compté : $code"
        }
    }

    val scanner = rememberLauncherForActivityResult(ScanContract()) { r -> r.contents?.let { traiter(it) } }

    TextButton(onClick = retour, modifier = Modifier.heightIn(min = 48.dp)) { Text("Autres campagnes") }
    Text(campagne.libelle, style = MaterialTheme.typography.titleMedium)
    Text("${campagne.scannes} exemplaires scannés", modifier = Modifier.testTag("recolement-compte"))
    info?.let { Text(it, modifier = Modifier.semantics { liveRegion = LiveRegionMode.Polite }.testTag("recolement-info")) }
    erreur?.let { Text(it, color = MaterialTheme.colorScheme.error, modifier = Modifier.semantics { liveRegion = LiveRegionMode.Polite }) }
    Button(
        enabled = !occupe,
        onClick = {
            scanner.launch(
                ScanOptions()
                    .setDesiredBarcodeFormats(listOf(ScanOptions.CODE_128, ScanOptions.CODE_39, ScanOptions.EAN_13, ScanOptions.QR_CODE))
                    .setPrompt("Visez le code-barres de l'exemplaire")
                    .setBeepEnabled(true),
            )
        },
        modifier = Modifier.fillMaxWidth().heightIn(min = 48.dp).testTag("recolement-scanner"),
    ) { Text("Scanner") }
    OutlinedTextField(
        saisie, { saisie = it.take(40) },
        label = { Text("Ou saisissez le code-barres") },
        singleLine = true,
        modifier = Modifier.fillMaxWidth().testTag("recolement-saisie"),
    )
    OutlinedButton(
        enabled = !occupe && saisie.isNotBlank(),
        onClick = { val c = saisie; saisie = ""; traiter(c) },
        modifier = Modifier.fillMaxWidth().heightIn(min = 48.dp).testTag("recolement-valider"),
    ) { Text("Valider le code") }
    OutlinedButton(
        enabled = !occupe,
        onClick = { agir { bilan = modele.client!!.bilanRecolementCdi(campagne.id) } },
        modifier = Modifier.fillMaxWidth().heightIn(min = 48.dp).testTag("recolement-bilan"),
    ) { Text("Voir le bilan") }
    bilan?.let { b ->
        HorizontalDivider()
        Text(RecolementCdiRegles.resume(b))
        Lignes("Manquants", b.manquants)
        Lignes("Prêtés mais présents", b.enPretMaisPresents)
        Lignes("Mal rangés", b.malRanges)
        if (b.inconnus.isNotEmpty()) {
            Titre("Codes inconnus (${b.inconnus.size})")
            Text(b.inconnus.take(50).joinToString(", "))
        }
    }
    Text("La clôture et la déclaration des pertes se font sur le web.", style = MaterialTheme.typography.bodySmall)
}

/** Les 50 premières lignes seulement : le bilan complet se lit sur le web. */
@Composable
private fun Lignes(titre: String, lignes: List<LigneRecolementCdi>) {
    if (lignes.isEmpty()) return
    Titre(titre)
    lignes.take(50).forEach { Ligne(RecolementCdiRegles.libelleLigne(it), it.codeBarres) }
}
