package fr.scolia.mobile.app.ecrans

import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.Button
import androidx.compose.material3.Checkbox
import androidx.compose.material3.HorizontalDivider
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
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.unit.dp
import com.journeyapps.barcodescanner.ScanContract
import com.journeyapps.barcodescanner.ScanOptions
import fr.scolia.mobile.app.AppModele
import fr.scolia.mobile.app.ui.Chargeur
import fr.scolia.mobile.app.ui.DIALOGUE_SECURISE
import fr.scolia.mobile.app.ui.MessageErreur
import fr.scolia.mobile.app.ui.Titre
import fr.scolia.mobile.core.AccueilPortesOuvertes
import fr.scolia.mobile.core.CorpsSignatureContrat
import fr.scolia.mobile.core.Demarches
import fr.scolia.mobile.core.DetailDemarche
import fr.scolia.mobile.core.Lecture
import fr.scolia.mobile.core.ResumeDemarche
import fr.scolia.mobile.core.deposerPieceDemarche
import fr.scolia.mobile.core.detailDemarche
import fr.scolia.mobile.core.mesDemarches
import fr.scolia.mobile.core.ouvrirDemarches
import fr.scolia.mobile.core.pointerVisiteur
import fr.scolia.mobile.core.repondrePlace
import fr.scolia.mobile.core.signerContrat
import kotlinx.coroutines.launch

/** Déclarations des écrans (une ligne chacune dans [RegistreEcrans]). */
val ecranDemarches = EcranDeclare(Demarches.MODULE) { m, _, _ -> EcranDemarches(m) }
val ecranPortesOuvertes = EcranDeclare(AccueilPortesOuvertes.MODULE) { m, _, _ -> EcranPortesOuvertes(m) }

/**
 * Mes démarches (inscriptions, socle 3) : les demandes d'admission de la famille, la décision publiée, la réponse à la
 * place proposée, le contrat à signer et les pièces. Rien n'est gardé hors ligne.
 */
@Composable
fun EcranDemarches(modele: AppModele) {
    val client = modele.client!!
    var version by remember { mutableIntStateOf(0) }
    var jeton by remember { mutableStateOf<String?>(null) }
    var ouvert by remember { mutableStateOf<String?>(null) }
    Column(Modifier.verticalScroll(rememberScrollState()), verticalArrangement = Arrangement.spacedBy(8.dp)) {
        Titre("Mes démarches")
        Chargeur(
            "demarches:$version",
            modele::sessionPerdue,
            {
                val j = client.ouvrirDemarches()
                jeton = j
                Lecture(client.mesDemarches(j), false, System.currentTimeMillis())
            },
        ) { espace, _ ->
            val liste = Demarches.admissions(espace)
            val j = jeton
            if (liste.isEmpty()) Text("Aucune demande d'admission à suivre.")
            liste.forEach { d ->
                Column(Modifier.fillMaxWidth().testTag("demarche-${d.id}"), verticalArrangement = Arrangement.spacedBy(4.dp)) {
                    Text(Demarches.titre(d), style = MaterialTheme.typography.titleMedium)
                    Text(Demarches.detail(d), style = MaterialTheme.typography.bodyMedium)
                    OutlinedButton(
                        onClick = { ouvert = if (ouvert == d.id) null else d.id },
                        modifier = Modifier.heightIn(min = 48.dp).testTag("demarche-ouvrir-${d.id}"),
                    ) { Text(if (ouvert == d.id) "Refermer" else "Ouvrir le dossier") }
                    if (ouvert == d.id && j != null) DetailDossier(modele, j, d) { version++ }
                }
                HorizontalDivider()
            }
        }
    }
}

@Composable
private fun DetailDossier(modele: AppModele, jeton: String, dossier: ResumeDemarche, change: () -> Unit) {
    val client = modele.client!!
    var version by remember(dossier.id) { mutableIntStateOf(0) }
    Chargeur(
        "demarche:${dossier.id}:$version",
        modele::sessionPerdue,
        { Lecture(client.detailDemarche(jeton, dossier.id), false, System.currentTimeMillis()) },
    ) { d: DetailDemarche, _ ->
        Column(verticalArrangement = Arrangement.spacedBy(8.dp)) {
            Decision(modele, jeton, dossier, d) { version++; change() }
            Contrat(modele, jeton, dossier, d) { version++ }
            if (d.pieces.isNotEmpty()) Text("Pièces demandées", style = MaterialTheme.typography.titleSmall)
            d.pieces.forEach { p ->
                LignePiece(
                    modele,
                    dossier.id,
                    p,
                    { code, corps, cle -> client.deposerPieceDemarche(jeton, dossier.id, code, corps, cle) },
                ) { version++ }
            }
        }
    }
}

@Composable
private fun Decision(modele: AppModele, jeton: String, dossier: ResumeDemarche, detail: DetailDemarche, fait: () -> Unit) {
    val client = modele.client!!
    val portee = rememberCoroutineScope()
    var choix by remember { mutableStateOf<String?>(null) }
    var message by remember { mutableStateOf<String?>(null) }
    var envoi by remember { mutableStateOf(false) }
    val d = detail.decision
    if (!d.publiee) return
    Text(Demarches.libelleSens(d.sens), style = MaterialTheme.typography.titleSmall)
    d.offre?.let { Text(it) }
    d.motifCommunique?.takeIf { it.isNotBlank() }?.let { Text(it) }
    d.reserve?.takeIf { it.isNotBlank() }?.let { Text("Sous réserve : $it") }
    d.positionAttente?.let { Text("Votre position sur la liste d'attente : $it.") }
    d.conditions.forEach { Text("${it.libelle} : ${if (it.remplie) "fait" else "à faire"}", style = MaterialTheme.typography.bodySmall) }
    if (Demarches.peutRepondre(d)) {
        d.proposition?.repondreAvant?.let { Text("Réponse attendue avant le ${fr.scolia.mobile.core.Reinscription.jour(it)}.") }
        Button(onClick = { choix = "acceptee" }, modifier = Modifier.heightIn(min = 48.dp).testTag("place-accepter")) { Text("J'accepte la place") }
        OutlinedButton(onClick = { choix = "declinee" }, modifier = Modifier.heightIn(min = 48.dp).testTag("place-refuser")) { Text("Je refuse la place") }
    }
    MessageErreur(message)
    val reponse = choix ?: return
    AlertDialog(
        properties = DIALOGUE_SECURISE,
        onDismissRequest = { if (!envoi) choix = null },
        title = { Text(if (reponse == "acceptee") "Accepter la place ?" else "Renoncer à la place ?") },
        text = {
            Text(
                if (reponse == "acceptee") "L'établissement sera prévenu que ${Demarches.titre(dossier)} vient."
                else "La place proposée à ${Demarches.titre(dossier)} sera perdue.",
            )
        },
        confirmButton = {
            TextButton(
                enabled = !envoi,
                modifier = Modifier.heightIn(min = 48.dp).testTag("place-confirmer"),
                onClick = {
                    envoi = true
                    message = null
                    portee.launch {
                        message = action(modele) {
                            modele.cles.executer("demarche-place:${dossier.id}:$reponse") { k -> client.repondrePlace(jeton, dossier.id, reponse, k) }
                            fait()
                            "Réponse enregistrée."
                        }
                        envoi = false
                        choix = null
                    }
                },
            ) { Text("Confirmer") }
        },
        dismissButton = { TextButton(enabled = !envoi, onClick = { choix = null }) { Text("Retour") } },
    )
}

@Composable
private fun Contrat(modele: AppModele, jeton: String, dossier: ResumeDemarche, detail: DetailDemarche, signe: () -> Unit) {
    val client = modele.client!!
    val portee = rememberCoroutineScope()
    val contrat = detail.contrat ?: return
    var lire by remember { mutableStateOf(false) }
    var nom by remember { mutableStateOf("") }
    var accepte by remember { mutableStateOf(false) }
    var message by remember { mutableStateOf<String?>(null) }
    var envoi by remember { mutableStateOf(false) }
    Text("Contrat de scolarisation", style = MaterialTheme.typography.titleSmall)
    TextButton(onClick = { lire = !lire }, modifier = Modifier.heightIn(min = 48.dp).testTag("contrat-lire")) {
        Text(if (lire) "Masquer le contrat" else "Lire le contrat")
    }
    if (lire) Text(contrat.texte, style = MaterialTheme.typography.bodySmall)
    if (!Demarches.aSigner(contrat)) {
        Text("Signé par ${contrat.signataireNom.orEmpty()}.")
        return
    }
    OutlinedTextField(nom, { nom = it.take(200) }, label = { Text("Votre nom et votre prénom") }, singleLine = true, modifier = Modifier.fillMaxWidth().testTag("contrat-nom"))
    Row(verticalAlignment = Alignment.CenterVertically) {
        Checkbox(accepte, { accepte = it }, modifier = Modifier.testTag("contrat-accord"))
        Text("J'ai lu le contrat et je l'accepte")
    }
    Button(
        enabled = !envoi,
        modifier = Modifier.heightIn(min = 48.dp).testTag("contrat-signer"),
        onClick = {
            message = Demarches.erreurSignature(nom, accepte)
            if (message != null) return@Button
            envoi = true
            portee.launch {
                message = action(modele) {
                    val corps = CorpsSignatureContrat(nom.trim(), contrat.empreinte, accepte)
                    modele.cles.executer("demarche-contrat:${dossier.id}:${contrat.empreinte}:${corps.nom}") { k -> client.signerContrat(jeton, dossier.id, corps, k) }
                    signe()
                    "Contrat signé."
                }
                envoi = false
            }
        },
    ) { Text(if (envoi) "Signature…" else "Signer le contrat") }
    MessageErreur(message)
}

/** Portes ouvertes : l'accueil lit le code présenté par la famille, la visite est notée « venu ». */
@Composable
fun EcranPortesOuvertes(modele: AppModele) {
    val client = modele.client!!
    val portee = rememberCoroutineScope()
    var message by remember { mutableStateOf<String?>(null) }
    var pointes by remember { mutableIntStateOf(0) }

    val scanner = rememberLauncherForActivityResult(ScanContract()) { r ->
        val code = r.contents ?: return@rememberLauncherForActivityResult
        val visite = AccueilPortesOuvertes.visite(code)
        if (visite == null) {
            message = AccueilPortesOuvertes.CODE_INCONNU
        } else {
            portee.launch {
                message = action(modele) {
                    modele.cles.executer("po-venu:$visite") { k -> client.pointerVisiteur(visite, k) }
                    pointes++
                    "Visiteur noté présent."
                }
            }
        }
    }
    Column(verticalArrangement = Arrangement.spacedBy(8.dp)) {
        Titre("Portes ouvertes")
        Button(
            modifier = Modifier.fillMaxWidth().heightIn(min = 56.dp).testTag("po-scanner"),
            onClick = {
                scanner.launch(
                    ScanOptions().setDesiredBarcodeFormats(ScanOptions.QR_CODE).setPrompt("Visez le code du visiteur").setBeepEnabled(false),
                )
            },
        ) { Text("Lire un code") }
        message?.let { Text(it, Modifier.testTag("po-message")) }
        if (pointes > 0) Text("$pointes visiteur(s) noté(s) depuis l'ouverture de cet écran.")
    }
}
