package fr.scolia.mobile.app.ecrans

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
import fr.scolia.mobile.core.Lecture
import fr.scolia.mobile.core.NoteFrais
import fr.scolia.mobile.core.NotesFrais
import fr.scolia.mobile.core.annulerNoteFrais
import fr.scolia.mobile.core.creerNoteFrais
import fr.scolia.mobile.core.deposerJustificatif
import fr.scolia.mobile.core.lienJustificatif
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
 * Comptabilité, notes de frais (socle 48, CG6b ; CG-M1) : photographier le ticket, saisir la dépense, soumettre sa note et suivre
 * son état ; pour un valideur, la liste « À valider » avec ouverture du justificatif, puis valider, refuser ou renvoyer. Rien n'est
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
                        Column(Modifier.clickable { info = null; choisie = x }.testTag("ndf-${x.id}")) { Ligne(NotesFrais.titre(x), NotesFrais.detail(x)) }
                        HorizontalDivider()
                    }
                    TextButton(onClick = recharger, modifier = Modifier.heightIn(min = 48.dp)) { Text("Actualiser") }
                }
            }
        }
        Text("Les trajets au barème kilométrique et les notes de plusieurs dépenses se saisissent sur le web.", style = MaterialTheme.typography.bodySmall)
    }
}

@Composable
private fun NouvelleNote(modele: AppModele, onCreee: (NoteFrais) -> Unit) {
    val client = modele.client!!
    val contexte = LocalContext.current
    val portee = rememberCoroutineScope()
    var objet by remember { mutableStateOf("") }
    var date by remember { mutableStateOf(LocalDate.now(ZoneId.of("Europe/Paris")).toString()) }
    var nature by remember { mutableStateOf("repas") }
    var libelle by remember { mutableStateOf("") }
    var montant by remember { mutableStateOf("") }
    var tva by remember { mutableStateOf("0") }
    var justificatif by remember { mutableStateOf<String?>(null) }
    var nomFichier by remember { mutableStateOf("") }
    var photoEnCours by remember { mutableStateOf(false) }
    var erreur by remember { mutableStateOf<String?>(null) }
    var envoi by remember { mutableStateOf(false) }
    var confirmer by remember { mutableStateOf(false) }
    val aujourdhui = LocalDate.now(ZoneId.of("Europe/Paris")).toString()
    val corps = NotesFrais.corps(objet, date, nature, libelle, montant, tva, justificatif, aujourdhui)

    // Prépare (redressement, réduction, retrait des métadonnées) puis dépose le fichier : le serveur rend l'identifiant à joindre.
    val deposer: (Uri) -> Unit = { uri ->
        photoEnCours = true
        erreur = null
        portee.launch {
            try {
                val horodatage = Instant.now().toEpochMilli().toString()
                val pret = withContext(Dispatchers.IO) { PhotoJustificatif.preparer(contexte.contentResolver, uri, horodatage) }
                if (pret == null) {
                    erreur = NotesFrais.MESSAGE_PHOTO_ILLISIBLE
                } else {
                    val r = modele.cles.executer(NotesFrais.intentionDeposer(pret.nom, pret.octets.size)) { k -> client.deposerJustificatif(pret.nom, pret.octets, k) }
                    justificatif = r.objetId
                    nomFichier = pret.nom
                }
            } catch (x: ErreurApi.NonAuthentifie) {
                modele.sessionPerdue()
            } catch (x: ErreurApi.AppliTropAncienne) {
                MiseAJour.exiger(x.message)
            } catch (x: kotlinx.coroutines.CancellationException) {
                throw x
            } catch (x: ErreurApi.HorsLigne) {
                erreur = NotesFrais.MESSAGE_COUPURE
            } catch (x: Exception) {
                erreur = x.message ?: NotesFrais.MESSAGE_PHOTO_ILLISIBLE
            } finally {
                photoEnCours = false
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
        if (accordee) lancerAppareil() else erreur = "L'accès à l'appareil photo est refusé. Vous pouvez choisir une photo ou un PDF déjà enregistré."
    }
    val choisir = rememberLauncherForActivityResult(ActivityResultContracts.OpenDocument()) { u -> if (u != null) deposer(u) }

    Column(verticalArrangement = Arrangement.spacedBy(6.dp), modifier = Modifier.testTag("ndf-nouvelle")) {
        OutlinedTextField(objet, { objet = it.take(NotesFrais.MAX_LIBELLE) }, label = { Text("Objet de la note") }, modifier = Modifier.fillMaxWidth())
        Text("Nature de la dépense", style = MaterialTheme.typography.labelLarge)
        Row(horizontalArrangement = Arrangement.spacedBy(6.dp)) {
            NotesFrais.NATURES.take(3).forEach { (code, lib) -> FilterChip(nature == code, { nature = code }, label = { Text(lib) }) }
        }
        Row(horizontalArrangement = Arrangement.spacedBy(6.dp)) {
            NotesFrais.NATURES.drop(3).forEach { (code, lib) -> FilterChip(nature == code, { nature = code }, label = { Text(lib) }) }
        }
        OutlinedTextField(date, { date = it.take(10) }, label = { Text("Date de la dépense (AAAA-MM-JJ)") }, modifier = Modifier.fillMaxWidth())
        OutlinedTextField(libelle, { libelle = it.take(NotesFrais.MAX_LIBELLE) }, label = { Text("Libellé") }, modifier = Modifier.fillMaxWidth())
        Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
            OutlinedTextField(montant, { montant = it.take(12) }, label = { Text("Montant TTC (€)") }, modifier = Modifier.weight(1f))
            OutlinedTextField(tva, { tva = it.take(5) }, label = { Text("Dont TVA (%)") }, modifier = Modifier.weight(1f))
        }
        Text("Justificatif (obligatoire)", style = MaterialTheme.typography.labelLarge)
        Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
            OutlinedButton(
                enabled = !photoEnCours,
                modifier = Modifier.heightIn(min = 48.dp).testTag("ndf-photo"),
                onClick = {
                    erreur = null
                    if (ContextCompat.checkSelfPermission(contexte, Manifest.permission.CAMERA) == PackageManager.PERMISSION_GRANTED) lancerAppareil()
                    else permission.launch(Manifest.permission.CAMERA)
                },
            ) { Text("Photographier le ticket") }
            OutlinedButton(
                enabled = !photoEnCours,
                modifier = Modifier.heightIn(min = 48.dp).testTag("ndf-fichier"),
                onClick = { erreur = null; choisir.launch(arrayOf("image/*", "application/pdf")) },
            ) { Text("Choisir un fichier") }
        }
        if (photoEnCours) Text("Envoi du justificatif…", Modifier.semantics { liveRegion = LiveRegionMode.Polite })
        if (justificatif != null) {
            Text("Justificatif joint : $nomFichier", Modifier.semantics { liveRegion = LiveRegionMode.Polite }.testTag("ndf-joint"))
            TextButton(onClick = { justificatif = null; nomFichier = "" }, modifier = Modifier.heightIn(min = 48.dp)) { Text("Retirer le justificatif") }
        }
        MessageErreur(erreur)
        Button(onClick = { erreur = null; confirmer = true }, enabled = corps != null && !envoi && !photoEnCours, modifier = Modifier.heightIn(min = 48.dp).testTag("ndf-creer")) { Text("Créer la note") }
    }
    if (confirmer && corps != null) {
        AlertDialog(
            properties = DIALOGUE_SECURISE,
            onDismissRequest = { if (!envoi) confirmer = false },
            title = { Text("Enregistrer cette note en brouillon ?") },
            text = { Text("${corps.objet} · ${NotesFrais.euros(corps.lignes.first().montantTtcCentimes)} TTC. Vous la soumettrez ensuite à validation.") },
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
    TextButton(onClick = onRetour, modifier = Modifier.heightIn(min = 48.dp).testTag("ndf-retour")) { Text("‹ Retour à la liste") }
    MessageErreur(erreur)
    Chargeur("ndf-detail#${n.id}#$version", modele::sessionPerdue, { directeNdf(client.noteFrais(n.id)) }) { det, recharger ->
        val x = det.note
        Ligne(NotesFrais.titre(x), NotesFrais.detail(x))
        x.motifDecision?.let { Text("Motif : $it", style = MaterialTheme.typography.bodyMedium) }
        Titre("Dépenses")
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
        }
        det.alertes.forEach { Text(it, color = MaterialTheme.colorScheme.error, style = MaterialTheme.typography.bodyMedium) }
        if (det.decisions.isNotEmpty()) {
            Titre("Historique")
            det.decisions.forEach { d -> Ligne(d.etape.ifEmpty { "étape" } + " · " + d.decision, d.motif) }
        }
        if (!aValider && NotesFrais.soumettable(x) && !NotesFrais.justificatifsComplets(det)) {
            Text("Un justificatif manque : joignez-le sur le web avant de soumettre.", color = MaterialTheme.colorScheme.error, style = MaterialTheme.typography.bodyMedium)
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
