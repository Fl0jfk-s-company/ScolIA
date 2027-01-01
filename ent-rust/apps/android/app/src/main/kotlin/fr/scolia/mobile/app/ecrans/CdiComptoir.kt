package fr.scolia.mobile.app.ecrans

import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.Button
import androidx.compose.material3.Card
import androidx.compose.material3.FilterChip
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedButton
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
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
import fr.scolia.mobile.app.ui.DIALOGUE_SECURISE
import fr.scolia.mobile.app.ui.Ligne
import fr.scolia.mobile.app.ui.MiseAJour
import fr.scolia.mobile.app.ui.Titre
import fr.scolia.mobile.core.CodeCdi
import fr.scolia.mobile.core.ComptoirCdi
import fr.scolia.mobile.core.EmprunteurCdi
import fr.scolia.mobile.core.ErreurApi
import fr.scolia.mobile.core.ExemplaireCdi
import fr.scolia.mobile.core.FileComptoir
import fr.scolia.mobile.core.OperationComptoir
import fr.scolia.mobile.core.envoyerOperationComptoir
import fr.scolia.mobile.core.NoticeCdi
import fr.scolia.mobile.core.chercherNoticesCdi
import fr.scolia.mobile.core.OuvrirPretCdiBody
import fr.scolia.mobile.core.PretComptoirCdi
import fr.scolia.mobile.core.emprunteurCdi
import fr.scolia.mobile.core.exemplaireParCodeCdi
import fr.scolia.mobile.core.ouvrirPretCdi
import fr.scolia.mobile.core.pretsEnCoursCdi
import fr.scolia.mobile.core.prolongerPretComptoirCdi
import fr.scolia.mobile.core.retourCdi
import kotlinx.coroutines.launch

/** Déclaration de l'écran « Comptoir du CDI » (une ligne dans [RegistreEcrans]). */
val ecranCdiComptoir = EcranDeclare(ComptoirCdi.MODULE) { m, _, _ -> EcranCdiComptoir(m) }

/**
 * Comptoir du CDI (socle 45, lot BIB9) : scanner la carte de l'emprunteur puis les exemplaires pour prêter, scanner un
 * exemplaire pour enregistrer son retour, prolonger un prêt, lire l'état d'un exemplaire. Le serveur décide de tout ; la
 * dérogation (retard, maximum atteint) exige un motif et une confirmation. Le jeton de la carte reste en mémoire le temps du
 * passage (jamais sauvegardé, jamais affiché). Catalogage, cartes et séries de classe : web.
 */
@Composable
fun EcranCdiComptoir(modele: AppModele) {
    var mode by remember { mutableStateOf("pret") }
    // Secret de la carte : ni rememberSaveable (pas de sauvegarde d'état), ni affichage.
    var jeton by remember { mutableStateOf<String?>(null) }
    var emprunteur by remember { mutableStateOf<EmprunteurCdi?>(null) }
    var prets by remember { mutableStateOf<List<PretComptoirCdi>>(emptyList()) }
    var saisie by remember { mutableStateOf("") }
    var info by remember { mutableStateOf<String?>(null) }
    var erreur by remember { mutableStateOf<String?>(null) }
    var exemplaire by remember { mutableStateOf<ExemplaireCdi?>(null) }
    var notices by remember { mutableStateOf<List<NoticeCdi>>(emptyList()) }
    var occupe by remember { mutableStateOf(false) }
    var derogation by remember { mutableStateOf<OuvrirPretCdiBody?>(null) }
    var raison by remember { mutableStateOf("") }
    // Carte lue pendant une coupure : l'emprunteur n'est pas connu, les prêts sont gardés jusqu'au retour du réseau.
    var horsLigne by remember { mutableStateOf(false) }
    var file by remember { mutableStateOf(modele.fileComptoir.etat()) }
    val portee = rememberCoroutineScope()

    fun agir(travail: suspend () -> Unit) {
        occupe = true
        info = null
        erreur = null
        notices = emptyList()
        portee.launch {
            try {
                travail()
            } catch (e: ErreurApi.NonAuthentifie) {
                modele.sessionPerdue()
            } catch (e: ErreurApi.AppliTropAncienne) {
                MiseAJour.exiger(e.message)
            } catch (e: kotlinx.coroutines.CancellationException) {
                throw e
            } catch (e: ErreurApi.Introuvable) {
                erreur = "Introuvable : carte non reconnue ou exemplaire inconnu dans cet établissement."
            } catch (e: Exception) {
                erreur = e.message ?: "L'opération n'a pas abouti."
            } finally {
                occupe = false
            }
        }
    }

    fun terminer() {
        jeton = null
        emprunteur = null
        prets = emptyList()
        derogation = null
        raison = ""
        horsLigne = false
    }

    fun garder(genre: String, code: String, j: String?, cle: String) {
        val op = OperationComptoir(cle, genre, code, j, System.currentTimeMillis())
        if (modele.fileComptoir.ajouter(op)) {
            info = "Pas de réseau : ${FileComptoir.libelle(op).lowercase()} gardé sur l'appareil, envoi au retour du réseau."
        } else {
            erreur = "Trop d'opérations en attente : retrouvez le réseau avant de continuer."
        }
        file = modele.fileComptoir.etat()
    }

    fun envoyerFile() = agir {
        file = modele.fileComptoir.synchroniser { modele.client!!.envoyerOperationComptoir(it) }
        if (file.attente.isEmpty()) info = "Tout est envoyé."
    }

    LaunchedEffect(Unit) { if (file.attente.isNotEmpty()) envoyerFile() }

    suspend fun rafraichir(j: String) {
        val c = modele.client!!
        emprunteur = c.emprunteurCdi(j)
        prets = ComptoirCdi.pretsTries(c.pretsEnCoursCdi(j))
    }

    fun identifier(j: String) = agir {
        terminer()
        mode = "pret"
        exemplaire = null
        try {
            rafraichir(j)
        } catch (x: ErreurApi.HorsLigne) {
            horsLigne = true
            info = "Carte lue sans réseau : les prêts seront vérifiés à l'envoi."
        }
        jeton = j
    }

    fun preter(code: String, motif: String? = null) {
        val j = jeton
        val e = emprunteur
        if (j == null || (e == null && !horsLigne)) {
            erreur = "Scannez d'abord la carte de l'emprunteur."
            return
        }
        if (e == null) {
            info = null
            erreur = null
            garder("pret", code, j, java.util.UUID.randomUUID().toString())
            return
        }
        val corps = OuvrirPretCdiBody(j, code, motif)
        agir {
            try {
                val p = modele.cles.executer(ComptoirCdi.intentionPret(e.personneId, code)) { k -> modele.client!!.ouvrirPretCdi(corps, k) }
                info = "Prêt enregistré : ${ComptoirCdi.libellePret(p)}, ${ComptoirCdi.libelleEcheance(p)}."
                derogation = null
                raison = ""
                rafraichir(j)
            } catch (x: ErreurApi) {
                if (motif == null && ComptoirCdi.derogationPossible(x)) {
                    erreur = x.message
                    derogation = corps
                } else if (motif == null && x is ErreurApi.HorsLigne) {
                    val intention = ComptoirCdi.intentionPret(e.personneId, code)
                    garder("pret", code, j, modele.cles.cle(intention))
                    modele.cles.oublier(intention)
                } else {
                    throw x
                }
            }
        }
    }

    fun rendre(code: String) = agir {
        val intention = ComptoirCdi.intentionRetour(code)
        try {
            val r = modele.cles.executer(intention) { k -> modele.client!!.retourCdi(code, k) }
            info = ComptoirCdi.libelleRetour(r)
            jeton?.let { rafraichir(it) }
        } catch (x: ErreurApi.HorsLigne) {
            garder("retour", code, null, modele.cles.cle(intention))
            modele.cles.oublier(intention)
        }
    }

    fun verifier(code: String) = agir {
        exemplaire = null
        exemplaire = modele.client!!.exemplaireParCodeCdi(code)
    }

    fun chercherIsbn(isbn: String) = agir {
        exemplaire = null
        notices = modele.client!!.chercherNoticesCdi(isbn)
        if (notices.isEmpty()) info = "Aucune notice pour l'ISBN $isbn."
    }

    fun traiter(lu: String) {
        // En vérification, un EAN de livre (ISBN) cherche la notice plutôt qu'un exemplaire.
        val isbn = if (mode == "verifier") ComptoirCdi.isbn13(lu) else null
        if (isbn != null) {
            chercherIsbn(isbn)
            return
        }
        when (val c = ComptoirCdi.classer(lu)) {
            null -> erreur = "Code illisible : recommencez ou saisissez-le à la main."
            is CodeCdi.Carte -> identifier(c.jeton)
            is CodeCdi.Exemplaire -> when (mode) {
                "retour" -> rendre(c.code)
                "verifier" -> verifier(c.code)
                else -> preter(c.code)
            }
        }
    }

    val scanner = rememberLauncherForActivityResult(ScanContract()) { r -> r.contents?.let { traiter(it) } }

    Column(Modifier.verticalScroll(rememberScrollState()), verticalArrangement = Arrangement.spacedBy(8.dp)) {
        Titre("Comptoir du CDI")
        Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
            FilterChip(selected = mode == "pret", onClick = { mode = "pret" }, label = { Text("Prêt") }, modifier = Modifier.testTag("cdi-mode-pret"))
            FilterChip(selected = mode == "retour", onClick = { mode = "retour" }, label = { Text("Retour") }, modifier = Modifier.testTag("cdi-mode-retour"))
            FilterChip(selected = mode == "verifier", onClick = { mode = "verifier" }, label = { Text("Vérifier") }, modifier = Modifier.testTag("cdi-mode-verifier"))
        }
        Text(
            when (mode) {
                "retour" -> "Scannez chaque exemplaire rendu : le retour est enregistré aussitôt."
                "verifier" -> "Scannez un exemplaire pour lire son état, ou l'ISBN d'un livre pour trouver sa notice."
                else -> "Scannez la carte de l'emprunteur, puis les exemplaires à lui prêter."
            },
            style = MaterialTheme.typography.bodyMedium,
        )
        info?.let { Text(it, modifier = Modifier.semantics { liveRegion = LiveRegionMode.Polite }.testTag("cdi-info")) }
        erreur?.let { Text(it, color = MaterialTheme.colorScheme.error, modifier = Modifier.semantics { liveRegion = LiveRegionMode.Polite }.testTag("cdi-erreur")) }

        Button(
            enabled = !occupe,
            onClick = {
                scanner.launch(
                    ScanOptions()
                        .setDesiredBarcodeFormats(listOf(ScanOptions.CODE_128, ScanOptions.CODE_39, ScanOptions.EAN_13, ScanOptions.QR_CODE))
                        .setPrompt(if (mode == "pret" && emprunteur == null) "Visez la carte de l'emprunteur" else "Visez le code-barres de l'exemplaire")
                        .setBeepEnabled(true),
                )
            },
            modifier = Modifier.fillMaxWidth().heightIn(min = 48.dp).testTag("cdi-scanner"),
        ) { Text("Scanner") }
        OutlinedTextField(
            saisie, { saisie = it.take(128) },
            label = { Text("Ou saisissez le code-barres de l'exemplaire") },
            singleLine = true,
            keyboardOptions = KeyboardOptions(),
            modifier = Modifier.fillMaxWidth().testTag("cdi-saisie"),
        )
        OutlinedButton(
            enabled = !occupe && saisie.isNotBlank(),
            onClick = { val c = saisie; saisie = ""; traiter(c) },
            modifier = Modifier.fillMaxWidth().heightIn(min = 48.dp).testTag("cdi-valider-saisie"),
        ) { Text("Valider le code") }

        if (file.attente.isNotEmpty()) {
            HorizontalDivider()
            Text("${file.attente.size} opération(s) en attente d'envoi", style = MaterialTheme.typography.titleMedium, modifier = Modifier.testTag("cdi-attente"))
            file.attente.forEach { Text(FileComptoir.libelle(it)) }
            OutlinedButton(enabled = !occupe, onClick = { envoyerFile() }, modifier = Modifier.fillMaxWidth().heightIn(min = 48.dp).testTag("cdi-envoyer")) { Text("Envoyer maintenant") }
        }
        if (file.conflits.isNotEmpty()) {
            HorizontalDivider()
            Text("Refusés à l'envoi : à régler au comptoir", style = MaterialTheme.typography.titleMedium, color = MaterialTheme.colorScheme.error)
            file.conflits.forEach { Text(FileComptoir.libelleConflit(it)) }
            TextButton(onClick = { modele.fileComptoir.oublierConflits(); file = modele.fileComptoir.etat() }, modifier = Modifier.heightIn(min = 48.dp).testTag("cdi-conflits-vus")) { Text("C'est réglé") }
        }

        val e = emprunteur
        if (e == null && horsLigne) {
            TextButton(onClick = { terminer() }, modifier = Modifier.heightIn(min = 48.dp)) { Text("Terminer ce passage") }
        }
        if (e != null) {
            HorizontalDivider()
            Card(Modifier.fillMaxWidth().testTag("cdi-emprunteur")) {
                Column(Modifier.padding(16.dp), verticalArrangement = Arrangement.spacedBy(4.dp)) {
                    Text(ComptoirCdi.nomComplet(e), style = MaterialTheme.typography.titleMedium)
                    Text(ComptoirCdi.libelleCategorie(e.categorie))
                    Text(ComptoirCdi.libelleComptes(e))
                }
            }
            if (prets.isEmpty()) Text("Aucun prêt en cours.")
            prets.forEach { p ->
                Ligne(ComptoirCdi.libellePret(p), ComptoirCdi.libelleEcheance(p))
                OutlinedButton(
                    enabled = !occupe,
                    onClick = {
                        agir {
                            try {
                                val n = modele.cles.executer(ComptoirCdi.intentionProlongation(p.id)) { k -> modele.client!!.prolongerPretComptoirCdi(p.id, k) }
                                info = "Prêt prolongé : ${ComptoirCdi.libelleEcheance(n)}."
                                jeton?.let { rafraichir(it) }
                            } catch (x: ErreurApi.Refus) {
                                erreur = x.message
                            }
                        }
                    },
                    modifier = Modifier.fillMaxWidth().heightIn(min = 48.dp).testTag("cdi-prolonger-${p.id}"),
                ) { Text("Prolonger") }
            }
            TextButton(onClick = { terminer() }, modifier = Modifier.heightIn(min = 48.dp).testTag("cdi-terminer")) { Text("Terminer ce passage") }
        }

        exemplaire?.let { x ->
            HorizontalDivider()
            Ligne(ComptoirCdi.libelleExemplaire(x), listOfNotNull(x.codeBarres.ifBlank { null }, x.cote, x.localisation.ifBlank { null }).joinToString(" · "), ComptoirCdi.libelleStatut(x.statut))
        }
        notices.forEach { n ->
            HorizontalDivider()
            Ligne(n.titre, n.auteurs.joinToString(", ") { a -> listOfNotNull(a.prenom, a.nom).joinToString(" ") }.ifBlank { null }, "${n.disponibles}/${n.exemplaires}")
            Text(if (n.exemplaires == 0L) "Aucun exemplaire" else "${n.disponibles} disponible(s) sur ${n.exemplaires}", style = MaterialTheme.typography.bodySmall)
        }
        Text("Le catalogage, les cartes et les séries de classe se font sur le web.", style = MaterialTheme.typography.bodySmall)
    }

    val d = derogation
    if (d != null) {
        val motif = ComptoirCdi.motifDerogation(raison)
        AlertDialog(
            properties = DIALOGUE_SECURISE,
            onDismissRequest = { if (!occupe) { derogation = null; raison = "" } },
            title = { Text("Prêter malgré tout ?") },
            text = {
                Column(verticalArrangement = Arrangement.spacedBy(8.dp)) {
                    Text("Le serveur a refusé ce prêt (retard ou maximum atteint). Une dérogation est consignée avec son motif.")
                    OutlinedTextField(
                        raison, { raison = it.replace("\n", " ").take(300) },
                        label = { Text("Motif (3 à 300 caractères)") },
                        singleLine = true,
                        modifier = Modifier.fillMaxWidth().testTag("cdi-motif"),
                    )
                }
            },
            confirmButton = {
                TextButton(
                    enabled = !occupe && motif != null,
                    onClick = { motif?.let { preter(d.codeBarres, it) } },
                    modifier = Modifier.testTag("cdi-deroger"),
                ) { Text("Prêter avec dérogation") }
            },
            dismissButton = { TextButton(enabled = !occupe, onClick = { derogation = null; raison = "" }) { Text("Annuler") } },
        )
    }
}
