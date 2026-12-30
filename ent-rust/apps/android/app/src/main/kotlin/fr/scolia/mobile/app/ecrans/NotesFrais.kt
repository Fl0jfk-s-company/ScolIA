package fr.scolia.mobile.app.ecrans

import androidx.compose.ui.semantics.Role
import android.Manifest
import android.content.pm.PackageManager
import android.net.Uri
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
import androidx.compose.runtime.getValue
import androidx.compose.runtime.key
import androidx.compose.runtime.mutableStateListOf
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.LocalUriHandler
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.semantics.LiveRegionMode
import androidx.compose.ui.semantics.liveRegion
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.unit.dp
import androidx.core.content.ContextCompat
import androidx.core.content.FileProvider
import fr.scolia.mobile.app.AppModele
import fr.scolia.mobile.app.ui.Chargeur
import fr.scolia.mobile.app.ui.DIALOGUE_SECURISE
import fr.scolia.mobile.app.ui.Ligne
import fr.scolia.mobile.app.ui.MessageErreur
import fr.scolia.mobile.app.ui.MiseAJour
import fr.scolia.mobile.app.ui.Titre
import fr.scolia.mobile.core.ErreurApi
import fr.scolia.mobile.core.EstimationKm
import fr.scolia.mobile.core.Lecture
import fr.scolia.mobile.core.LigneNoteFraisBody
import fr.scolia.mobile.core.NoteFrais
import fr.scolia.mobile.core.NotesFrais
import fr.scolia.mobile.core.annulerNoteFrais
import fr.scolia.mobile.core.creerNoteFrais
import fr.scolia.mobile.core.deposerJustificatif
import fr.scolia.mobile.core.estimerKm
import fr.scolia.mobile.core.lienJustificatif
import fr.scolia.mobile.core.modifierNoteFrais
import fr.scolia.mobile.core.noteFrais
import fr.scolia.mobile.core.notesFrais
import fr.scolia.mobile.core.refuserNoteFrais
import fr.scolia.mobile.core.renvoyerNoteFrais
import fr.scolia.mobile.core.soumettreNoteFrais
import fr.scolia.mobile.core.validerNoteFrais
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext
import java.io.File
import java.time.Instant
import java.time.LocalDate
import java.time.ZoneId

/** Déclaration de l'écran « Notes de frais » (une ligne dans [RegistreEcrans]). */
val ecranNotesFrais = EcranDeclare(NotesFrais.MODULE) { m, _, _ -> EcranNotesFrais(m) }

private fun <T> directeNdf(v: T): Lecture<T> = Lecture(v, false, System.currentTimeMillis())

/** Un geste en attente de confirmation : son code serveur, la question posée, et si un motif est exigé. */
private class GesteNdf(val code: String, val question: String, val motifObligatoire: Boolean)

private enum class VueNdf { MES, A_VALIDER, NOUVELLE }

/**
 * Comptabilité, notes de frais (socle 48, CG6b ; CG-M1) : photographier le ticket, saisir une ou plusieurs dépenses et des trajets au
 * barème kilométrique, joindre une pièce à une note encore ouverte, soumettre sa note et suivre son état ; pour un valideur, la liste « À valider » avec ouverture du justificatif, puis valider, refuser ou renvoyer. Rien n'est
 * mis en cache hors ligne ; chaque geste passe par une confirmation, et le serveur juge les droits, l'antivirus et les plafonds.
 */
@Composable
fun EcranNotesFrais(modele: AppModele) {
    var vue by remember { mutableStateOf(VueNdf.MES) }
    var choisie by remember { mutableStateOf<NoteFrais?>(null) }
    var version by remember { mutableIntStateOf(0) }
    var info by remember { mutableStateOf<String?>(null) }
    Column(Modifier.verticalScroll(rememberScrollState()), verticalArrangement = Arrangement.spacedBy(8.dp)) {
        Titre("Notes de frais")
        info?.let { Card(Modifier.fillMaxWidth().semantics { liveRegion = LiveRegionMode.Polite }.testTag("ndf-info")) { Text(it, Modifier.padding(16.dp)) } }
        val n = choisie
        if (n != null) {
            DetailNote(modele, n, vue == VueNdf.A_VALIDER, onRetour = { choisie = null; version++ }, onInfo = { info = it })
            return@Column
        }
        Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
            OutlinedButton({ vue = VueNdf.MES; info = null }, Modifier.heightIn(min = 48.dp).testTag("ndf-onglet-mes")) { Text("Mes notes") }
            OutlinedButton({ vue = VueNdf.A_VALIDER; info = null }, Modifier.heightIn(min = 48.dp).testTag("ndf-onglet-valider")) { Text("À valider") }
            Button({ vue = VueNdf.NOUVELLE; info = null }, Modifier.heightIn(min = 48.dp).testTag("ndf-onglet-nouvelle")) { Text("Nouvelle") }
        }
        when (vue) {
            VueNdf.NOUVELLE -> NouvelleNote(modele, onCreee = { info = "Note ${it.numero} enregistrée en brouillon."; version++; vue = VueNdf.MES; choisie = it })
            VueNdf.MES, VueNdf.A_VALIDER -> {
                val portee = if (vue == VueNdf.MES) "mes" else "a_valider"
                val client = modele.client!!
                Chargeur("ndf#$portee#$version", modele::sessionPerdue, {
                    directeNdf(NotesFrais.ordonner(try { client.notesFrais(portee) } catch (e: ErreurApi.Interdit) { emptyList() }))
                }) { l, recharger ->
                    if (l.isEmpty()) Text(if (vue == VueNdf.MES) "Aucune note de frais." else "Aucune note à valider.", style = MaterialTheme.typography.bodyMedium)
                    l.forEach { x ->
                        Column(Modifier.clickable(role = Role.Button) { info = null; choisie = x }.testTag("ndf-${x.id}")) { Ligne(NotesFrais.titre(x), NotesFrais.detail(x)) }
                        HorizontalDivider()
                    }
                    TextButton(onClick = recharger, modifier = Modifier.heightIn(min = 48.dp)) { Text("Actualiser") }
                }
            }
        }
        Text("La comptabilisation et le règlement des notes se font sur le web.", style = MaterialTheme.typography.bodySmall)
    }
}

/**
 * Photographier un ticket ou choisir un fichier, puis le déposer : le serveur rend l'identifiant à joindre à la ligne. Rien n'est
 * gardé sur l'appareil au-delà du dépôt (le fichier de l'appareil photo est supprimé), la position GPS de la photo est retirée.
 */
@Composable
private fun SelecteurJustificatif(modele: AppModele, idBase: String, actif: Boolean, onEnCours: (Boolean) -> Unit, onDepose: (String, String) -> Unit, onErreur: (String?) -> Unit) {
    val client = modele.client!!
    val contexte = LocalContext.current
    val portee = rememberCoroutineScope()
    // Prépare (redressement, réduction, retrait des métadonnées) puis dépose le fichier.
    val deposer: (Uri) -> Unit = { uri ->
        onEnCours(true)
        onErreur(null)
        portee.launch {
            try {
                val horodatage = Instant.now().toEpochMilli().toString()
                val pret = withContext(Dispatchers.IO) { PhotoJustificatif.preparer(contexte.contentResolver, uri, horodatage) }
                if (pret == null) {
                    onErreur(NotesFrais.MESSAGE_PHOTO_ILLISIBLE)
                } else {
                    val r = modele.cles.executer(NotesFrais.intentionDeposer(pret.nom, pret.octets.size)) { k -> client.deposerJustificatif(pret.nom, pret.octets, k) }
                    onDepose(r.objetId, pret.nom)
                }
            } catch (x: ErreurApi.NonAuthentifie) {
                modele.sessionPerdue()
            } catch (x: ErreurApi.AppliTropAncienne) {
                MiseAJour.exiger(x.message)
            } catch (x: kotlinx.coroutines.CancellationException) {
                throw x
            } catch (x: ErreurApi.HorsLigne) {
                onErreur(NotesFrais.MESSAGE_COUPURE)
            } catch (x: Exception) {
                onErreur(x.message ?: NotesFrais.MESSAGE_PHOTO_ILLISIBLE)
            } finally {
                onEnCours(false)
            }
        }
    }
    var uriPhoto by remember { mutableStateOf<Uri?>(null) }
    var fichierPhoto by remember { mutableStateOf<File?>(null) }
    val prendre = rememberLauncherForActivityResult(ActivityResultContracts.TakePicture()) { ok ->
        val u = uriPhoto
        if (ok && u != null) deposer(u)
        // Le fichier de l'appareil photo n'est gardé que le temps de sa lecture : supprimé dès le dépôt terminé ou abandonné.
        portee.launch { kotlinx.coroutines.delay(15_000); fichierPhoto?.delete() }
    }
    fun lancerAppareil() {
        val dossier = File(contexte.cacheDir, "justificatifs").apply { mkdirs() }
        val f = File(dossier, "ticket-${System.currentTimeMillis()}.jpg")
        fichierPhoto = f
        val u = FileProvider.getUriForFile(contexte, "${contexte.packageName}.fichiers", f)
        uriPhoto = u
        prendre.launch(u)
    }
    val permission = rememberLauncherForActivityResult(ActivityResultContracts.RequestPermission()) { accordee ->
        if (accordee) lancerAppareil() else onErreur("L'accès à l'appareil photo est refusé. Vous pouvez choisir une photo ou un PDF déjà enregistré.")
    }
    val choisir = rememberLauncherForActivityResult(ActivityResultContracts.OpenDocument()) { u -> if (u != null) deposer(u) }
    Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
        OutlinedButton(
            enabled = actif,
            modifier = Modifier.heightIn(min = 48.dp).testTag("$idBase-photo"),
            onClick = {
                onErreur(null)
                if (ContextCompat.checkSelfPermission(contexte, Manifest.permission.CAMERA) == PackageManager.PERMISSION_GRANTED) lancerAppareil()
                else permission.launch(Manifest.permission.CAMERA)
            },
        ) { Text("Photographier le ticket") }
        OutlinedButton(
            enabled = actif,
            modifier = Modifier.heightIn(min = 48.dp).testTag("$idBase-fichier"),
            onClick = { onErreur(null); choisir.launch(arrayOf("image/*", "application/pdf")) },
        ) { Text("Choisir un fichier") }
    }
}

/**
 * Saisie d'une ligne : une dépense (nature, montant, TVA, justificatif obligatoire) ou un trajet au barème kilométrique (trajet,
 * distance, puissance fiscale, estimation de l'indemnité). Rend la ligne validée à [onLigne], qui répond si la
 * saisie peut être vidée (faux tant que la ligne attend sa confirmation) ; le serveur reste seul juge à l'envoi.
 */
@Composable
private fun FormulaireLigne(modele: AppModele, idBase: String, libelleAjout: String, onLigne: (LigneNoteFraisBody) -> Boolean) {
    val client = modele.client!!
    val portee = rememberCoroutineScope()
    val aujourdhui = LocalDate.now(ZoneId.of("Europe/Paris")).toString()
    var trajetMode by remember { mutableStateOf(false) }
    var date by remember { mutableStateOf(aujourdhui) }
    var nature by remember { mutableStateOf("repas") }
    var libelle by remember { mutableStateOf("") }
    var montant by remember { mutableStateOf("") }
    var tva by remember { mutableStateOf("0") }
    var justificatif by remember { mutableStateOf<String?>(null) }
    var nomFichier by remember { mutableStateOf("") }
    var photoEnCours by remember { mutableStateOf(false) }
    var trajet by remember { mutableStateOf("") }
    var km by remember { mutableStateOf("") }
    var cv by remember { mutableStateOf("") }
    var erreur by remember { mutableStateOf<String?>(null) }
    var estimation by remember(date, km, cv, trajetMode) { mutableStateOf<EstimationKm?>(null) }
    var estimationEnCours by remember { mutableStateOf(false) }
    val ligne = if (trajetMode) NotesFrais.ligneTrajet(date, libelle, trajet, km, cv, aujourdhui)
    else NotesFrais.ligneDepense(date, nature, libelle, montant, tva, justificatif, aujourdhui)

    Column(verticalArrangement = Arrangement.spacedBy(6.dp), modifier = Modifier.testTag("$idBase-ligne")) {
        Row(horizontalArrangement = Arrangement.spacedBy(6.dp)) {
            FilterChip(!trajetMode, { trajetMode = false; erreur = null }, label = { Text("Dépense") }, modifier = Modifier.testTag("$idBase-mode-depense"))
            FilterChip(trajetMode, { trajetMode = true; erreur = null }, label = { Text("Trajet kilométrique") }, modifier = Modifier.testTag("$idBase-mode-trajet"))
        }
        if (!trajetMode) {
            Text("Nature de la dépense", style = MaterialTheme.typography.labelLarge)
            Row(horizontalArrangement = Arrangement.spacedBy(6.dp)) {
                NotesFrais.NATURES.take(3).forEach { (code, lib) -> FilterChip(nature == code, { nature = code }, label = { Text(lib) }) }
            }
            Row(horizontalArrangement = Arrangement.spacedBy(6.dp)) {
                NotesFrais.NATURES.drop(3).forEach { (code, lib) -> FilterChip(nature == code, { nature = code }, label = { Text(lib) }) }
            }
        }
        OutlinedTextField(date, { date = it.take(10) }, label = { Text(if (trajetMode) "Date du trajet (AAAA-MM-JJ)" else "Date de la dépense (AAAA-MM-JJ)") }, modifier = Modifier.fillMaxWidth())
        OutlinedTextField(libelle, { libelle = it.take(NotesFrais.MAX_LIBELLE) }, label = { Text("Libellé") }, modifier = Modifier.fillMaxWidth())
        if (trajetMode) {
            OutlinedTextField(trajet, { trajet = it.take(NotesFrais.MAX_LIBELLE) }, label = { Text("Trajet (départ, arrivée, motif)") }, modifier = Modifier.fillMaxWidth())
            Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                OutlinedTextField(km, { km = it.take(4) }, label = { Text("Distance (km)") }, modifier = Modifier.weight(1f))
                OutlinedTextField(cv, { cv = it.take(2) }, label = { Text("Puissance fiscale (CV)") }, modifier = Modifier.weight(1f))
            }
            OutlinedButton(
                enabled = ligne != null && !estimationEnCours,
                modifier = Modifier.heightIn(min = 48.dp).testTag("$idBase-estimer"),
                onClick = {
                    val l = ligne ?: return@OutlinedButton
                    estimationEnCours = true
                    erreur = null
                    portee.launch {
                        try {
                            estimation = client.estimerKm(l.dateDepense, l.distanceKm ?: 0, l.cvFiscaux ?: 0)
                        } catch (x: ErreurApi.NonAuthentifie) {
                            modele.sessionPerdue()
                        } catch (x: kotlinx.coroutines.CancellationException) {
                            throw x
                        } catch (x: Exception) {
                            erreur = x.message ?: "L'indemnité n'a pas pu être estimée."
                        } finally {
                            estimationEnCours = false
                        }
                    }
                },
            ) { Text("Estimer l'indemnité") }
            estimation?.let {
                Text(
                    "Indemnité estimée : ${NotesFrais.euros(it.indemniteCentimes)} (${it.cumulAvantKm} km déjà indemnisés cette année). Le barème du serveur fait foi à l'enregistrement.",
                    Modifier.semantics { liveRegion = LiveRegionMode.Polite }.testTag("$idBase-estimation"),
                    style = MaterialTheme.typography.bodyMedium,
                )
            }
            Text("Un trajet n'a pas de justificatif : le barème le justifie.", style = MaterialTheme.typography.bodySmall)
        } else {
            Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                OutlinedTextField(montant, { montant = it.take(12) }, label = { Text("Montant TTC (€)") }, modifier = Modifier.weight(1f))
                OutlinedTextField(tva, { tva = it.take(5) }, label = { Text("Dont TVA (%)") }, modifier = Modifier.weight(1f))
            }
            Text("Justificatif (obligatoire)", style = MaterialTheme.typography.labelLarge)
            SelecteurJustificatif(modele, idBase, !photoEnCours, { photoEnCours = it }, { id, nom -> justificatif = id; nomFichier = nom }, { erreur = it })
            if (photoEnCours) Text("Envoi du justificatif…", Modifier.semantics { liveRegion = LiveRegionMode.Polite })
            if (justificatif != null) {
                Text("Justificatif joint : $nomFichier", Modifier.semantics { liveRegion = LiveRegionMode.Polite }.testTag("$idBase-joint"))
                TextButton(onClick = { justificatif = null; nomFichier = "" }, modifier = Modifier.heightIn(min = 48.dp)) { Text("Retirer le justificatif") }
            }
        }
        MessageErreur(erreur)
        Button(
            enabled = ligne != null && !photoEnCours,
            modifier = Modifier.heightIn(min = 48.dp).testTag("$idBase-ajouter"),
            onClick = {
                val l = ligne ?: return@Button
                if (onLigne(l)) {
                    libelle = ""; montant = ""; justificatif = null; nomFichier = ""; trajet = ""; km = ""; erreur = null
                }
            },
        ) { Text(libelleAjout) }
    }
}

@Composable
private fun NouvelleNote(modele: AppModele, onCreee: (NoteFrais) -> Unit) {
    val client = modele.client!!
    val portee = rememberCoroutineScope()
    var objet by remember { mutableStateOf("") }
    val lignes = remember { mutableStateListOf<LigneNoteFraisBody>() }
    var erreur by remember { mutableStateOf<String?>(null) }
    var envoi by remember { mutableStateOf(false) }
    var confirmer by remember { mutableStateOf(false) }
    val corps = NotesFrais.note(objet, lignes.toList())

    Column(verticalArrangement = Arrangement.spacedBy(6.dp), modifier = Modifier.testTag("ndf-nouvelle")) {
        OutlinedTextField(objet, { objet = it.take(NotesFrais.MAX_LIBELLE) }, label = { Text("Objet de la note") }, modifier = Modifier.fillMaxWidth())
        Titre("Lignes de la note")
        if (lignes.isEmpty()) Text("Ajoutez une dépense ou un trajet : une note peut en porter plusieurs.", style = MaterialTheme.typography.bodyMedium)
        lignes.forEachIndexed { i, l ->
            Row(horizontalArrangement = Arrangement.spacedBy(8.dp), modifier = Modifier.fillMaxWidth()) {
                Text(NotesFrais.resume(l), Modifier.weight(1f).testTag("ndf-ligne-$i"), style = MaterialTheme.typography.bodyMedium)
                TextButton(onClick = { lignes.removeAt(i) }, modifier = Modifier.heightIn(min = 48.dp)) { Text("Retirer") }
            }
            HorizontalDivider()
        }
        FormulaireLigne(modele, "ndf", "Ajouter à la note") { lignes.add(it) }
        MessageErreur(erreur)
        Button(onClick = { erreur = null; confirmer = true }, enabled = corps != null && !envoi, modifier = Modifier.heightIn(min = 48.dp).testTag("ndf-creer")) { Text("Créer la note") }
    }
    if (confirmer && corps != null) {
        AlertDialog(
            properties = DIALOGUE_SECURISE,
            onDismissRequest = { if (!envoi) confirmer = false },
            title = { Text("Enregistrer cette note en brouillon ?") },
            text = {
                Text(
                    "${corps.objet} · ${corps.lignes.size} ligne(s) · ${NotesFrais.euros(NotesFrais.totalDepenses(corps.lignes))} TTC de dépenses" +
                        (if (corps.lignes.any { it.nature == NotesFrais.NATURE_KM }) ", trajets chiffrés par le barème" else "") + ". Vous la soumettrez ensuite à validation.",
                )
            },
            confirmButton = {
                TextButton(enabled = !envoi, modifier = Modifier.testTag("ndf-creer-confirmer"), onClick = {
                    envoi = true
                    portee.launch {
                        try {
                            val d = modele.cles.executer(NotesFrais.intentionCreer(corps)) { k -> client.creerNoteFrais(corps, k) }
                            onCreee(d.note)
                        } catch (x: ErreurApi.NonAuthentifie) {
                            modele.sessionPerdue()
                        } catch (x: ErreurApi.AppliTropAncienne) {
                            MiseAJour.exiger(x.message)
                        } catch (x: kotlinx.coroutines.CancellationException) {
                            throw x
                        } catch (x: ErreurApi.HorsLigne) {
                            erreur = NotesFrais.MESSAGE_COUPURE
                        } catch (x: Exception) {
                            erreur = x.message
                        } finally {
                            envoi = false
                            confirmer = false
                        }
                    }
                }) { Text("Enregistrer") }
            },
            dismissButton = { TextButton(enabled = !envoi, onClick = { confirmer = false }) { Text("Annuler") } },
        )
    }
}

/** Modification d'une note ouverte en attente de confirmation : la question posée et toutes les lignes à enregistrer (`PUT`). */
private class ModifNdf(val question: String, val lignes: List<LigneNoteFraisBody>)

@Composable
private fun DetailNote(modele: AppModele, n: NoteFrais, aValider: Boolean, onRetour: () -> Unit, onInfo: (String) -> Unit) {
    val client = modele.client!!
    val portee = rememberCoroutineScope()
    val liens = LocalUriHandler.current
    var version by remember { mutableIntStateOf(0) }
    var geste by remember { mutableStateOf<GesteNdf?>(null) }
    var motif by remember { mutableStateOf("") }
    var envoi by remember { mutableStateOf(false) }
    var erreur by remember { mutableStateOf<String?>(null) }
    var modif by remember { mutableStateOf<ModifNdf?>(null) }
    var ajout by remember { mutableStateOf(false) }
    var pieceEnCours by remember { mutableStateOf(false) }
    TextButton(onClick = onRetour, modifier = Modifier.heightIn(min = 48.dp).testTag("ndf-retour")) { Text("‹ Retour à la liste") }
    MessageErreur(erreur)
    Chargeur("ndf-detail#${n.id}#$version", modele::sessionPerdue, { directeNdf(client.noteFrais(n.id)) }) { det, recharger ->
        val x = det.note
        Ligne(NotesFrais.titre(x), NotesFrais.detail(x))
        x.motifDecision?.let { Text("Motif : $it", style = MaterialTheme.typography.bodyMedium) }
        Titre("Dépenses et trajets")
        det.lignes.forEach { l ->
            Ligne(l.libelle, NotesFrais.ligne(l))
            if (l.justificatifObjetId != null) {
                TextButton(
                    modifier = Modifier.heightIn(min = 48.dp).testTag("ndf-voir-${l.id}"),
                    onClick = {
                        portee.launch {
                            try {
                                val lien = client.lienJustificatif(x.id, l.id)
                                liens.openUri(NotesFrais.adresseAbsolue(client.baseUrl, lien.url))
                            } catch (e: ErreurApi.NonAuthentifie) {
                                modele.sessionPerdue()
                            } catch (e: kotlinx.coroutines.CancellationException) {
                                throw e
                            } catch (e: Exception) {
                                erreur = e.message ?: "Le justificatif n'a pas pu être ouvert."
                            }
                        }
                    },
                ) { Text("Voir le justificatif") }
            }
            if (!aValider && NotesFrais.piecePossible(x, l)) {
                // Une pièce se joint à une dépense d'une note encore ouverte ; la note est ré-enregistrée avec ses autres lignes inchangées.
                key(l.id) {
                    Text("Joindre le justificatif de « ${l.libelle} »", style = MaterialTheme.typography.labelLarge)
                    SelecteurJustificatif(modele, "ndf-piece-${l.id}", !pieceEnCours, { pieceEnCours = it }, { objet, nom ->
                        modif = ModifNdf("Joindre « $nom » à la dépense « ${l.libelle} » ?", NotesFrais.avecPiece(det.lignes, l.id, objet))
                    }, { erreur = it })
                }
            }
        }
        if (pieceEnCours) Text("Envoi du justificatif…", Modifier.semantics { liveRegion = LiveRegionMode.Polite })
        if (!aValider && NotesFrais.modifiable(x)) {
            OutlinedButton(onClick = { ajout = !ajout }, modifier = Modifier.heightIn(min = 48.dp).testTag("ndf-ajouter-ligne")) { Text(if (ajout) "Fermer la saisie" else "Ajouter une dépense ou un trajet") }
            if (ajout) {
                FormulaireLigne(modele, "ndf-ajout", "Ajouter à la note") { neuve ->
                    val lignes = NotesFrais.avecLigne(det.lignes, neuve)
                    erreur = null
                    if (lignes == null) erreur = "Une note porte au plus ${NotesFrais.MAX_LIGNES} lignes."
                    else modif = ModifNdf("Ajouter « ${neuve.libelle} » (${NotesFrais.resume(neuve)}) à la note ${x.numero} ?", lignes)
                    // La saisie et sa photo restent jusqu'à l'enregistrement, qui ferme le formulaire.
                    false
                }
            }
        }
        det.alertes.forEach { Text(it, color = MaterialTheme.colorScheme.error, style = MaterialTheme.typography.bodyMedium) }
        if (det.decisions.isNotEmpty()) {
            Titre("Historique")
            det.decisions.forEach { d -> Ligne(d.etape.ifEmpty { "étape" } + " · " + d.decision, d.motif) }
        }
        if (!aValider && NotesFrais.soumettable(x) && !NotesFrais.justificatifsComplets(det)) {
            Text("Un justificatif manque : joignez-le à la dépense concernée avant de soumettre.", color = MaterialTheme.colorScheme.error, style = MaterialTheme.typography.bodyMedium)
        }
        Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
            if (!aValider && NotesFrais.soumettable(x)) {
                Button(
                    enabled = NotesFrais.justificatifsComplets(det),
                    onClick = { motif = ""; geste = GesteNdf("soumettre", NotesFrais.questionSoumettre(x), false) },
                    modifier = Modifier.heightIn(min = 48.dp).testTag("ndf-soumettre"),
                ) { Text("Soumettre") }
            }
            if (aValider && NotesFrais.decidable(x)) {
                Button(onClick = { motif = ""; geste = GesteNdf("valider", NotesFrais.questionValider(x), false) }, modifier = Modifier.heightIn(min = 48.dp).testTag("ndf-valider")) { Text("Valider") }
                OutlinedButton(onClick = { motif = ""; geste = GesteNdf("renvoyer", NotesFrais.questionRenvoyer(x), true) }, modifier = Modifier.heightIn(min = 48.dp).testTag("ndf-renvoyer")) { Text("Renvoyer") }
                OutlinedButton(onClick = { motif = ""; geste = GesteNdf("refuser", NotesFrais.questionRefuser(x), true) }, modifier = Modifier.heightIn(min = 48.dp).testTag("ndf-refuser")) { Text("Refuser") }
            }
        }
        if (!aValider && NotesFrais.annulable(x)) {
            OutlinedButton(onClick = { motif = ""; geste = GesteNdf("annuler", "Annuler la note ${x.numero} ?", true) }, modifier = Modifier.heightIn(min = 48.dp).testTag("ndf-annuler")) { Text("Annuler la note") }
        }
        TextButton(onClick = recharger, modifier = Modifier.heightIn(min = 48.dp)) { Text("Actualiser") }
    }
    modif?.let { m ->
        AlertDialog(
            properties = DIALOGUE_SECURISE,
            onDismissRequest = { if (!envoi) modif = null },
            title = { Text(m.question) },
            text = { MessageErreur(erreur) },
            confirmButton = {
                TextButton(enabled = !envoi, modifier = Modifier.testTag("ndf-modifier-confirmer"), onClick = {
                    envoi = true
                    erreur = null
                    portee.launch {
                        try {
                            modele.cles.executer(NotesFrais.intentionModifier(n.id, m.lignes)) { k -> client.modifierNoteFrais(n.id, m.lignes, k) }
                            onInfo("Note ${n.numero} : enregistrée.")
                            modif = null
                            ajout = false
                            version++
                        } catch (e: ErreurApi.NonAuthentifie) {
                            modele.sessionPerdue()
                        } catch (e: ErreurApi.AppliTropAncienne) {
                            MiseAJour.exiger(e.message)
                        } catch (e: kotlinx.coroutines.CancellationException) {
                            throw e
                        } catch (e: ErreurApi.HorsLigne) {
                            erreur = NotesFrais.MESSAGE_COUPURE
                        } catch (e: Exception) {
                            erreur = e.message
                        } finally {
                            // Après un échec, le dialogue reste ouvert : la pièce déjà déposée n'est pas à photographier de nouveau.
                            envoi = false
                        }
                    }
                }) { Text("Enregistrer") }
            },
            dismissButton = { TextButton(enabled = !envoi, onClick = { modif = null }) { Text("Retour") } },
        )
    }
    geste?.let { g ->
        val motifOk = !g.motifObligatoire || NotesFrais.motifRecevable(motif)
        AlertDialog(
            properties = DIALOGUE_SECURISE,
            onDismissRequest = { if (!envoi) geste = null },
            title = { Text(g.question) },
            text = {
                if (g.motifObligatoire) {
                    OutlinedTextField(motif, { motif = it.take(NotesFrais.MAX_TEXTE) }, label = { Text("Motif (obligatoire)") }, minLines = 2, modifier = Modifier.fillMaxWidth())
                }
            },
            confirmButton = {
                TextButton(
                    enabled = !envoi && motifOk,
                    modifier = Modifier.testTag("ndf-confirmer"),
                    onClick = {
                        envoi = true
                        portee.launch {
                            try {
                                val cle = NotesFrais.intention(g.code, n.id, motif)
                                modele.cles.executer(cle) { k ->
                                    when (g.code) {
                                        "soumettre" -> client.soumettreNoteFrais(n.id, k)
                                        "valider" -> client.validerNoteFrais(n.id, k)
                                        "refuser" -> client.refuserNoteFrais(n.id, motif, k)
                                        "renvoyer" -> client.renvoyerNoteFrais(n.id, motif, k)
                                        else -> client.annulerNoteFrais(n.id, motif, k)
                                    }
                                }
                                onInfo("Note ${n.numero} : geste enregistré.")
                                version++
                            } catch (e: ErreurApi.NonAuthentifie) {
                                modele.sessionPerdue()
                            } catch (e: ErreurApi.AppliTropAncienne) {
                                MiseAJour.exiger(e.message)
                            } catch (e: kotlinx.coroutines.CancellationException) {
                                throw e
                            } catch (e: ErreurApi.HorsLigne) {
                                erreur = NotesFrais.MESSAGE_COUPURE
                            } catch (e: Exception) {
                                erreur = e.message
                            } finally {
                                envoi = false
                                geste = null
                            }
                        }
                    },
                ) { Text("Confirmer") }
            },
            dismissButton = { TextButton(enabled = !envoi, onClick = { geste = null }) { Text("Retour") } },
        )
    }
}
