package fr.scolia.mobile.app.ecrans

import androidx.compose.ui.semantics.Role
import android.content.Context
import android.net.Uri
import android.provider.OpenableColumns
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.result.contract.ActivityResultContracts
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.material3.Button
import androidx.compose.material3.Card
import androidx.compose.material3.Checkbox
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedButton
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.Switch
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
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.unit.dp
import fr.scolia.mobile.app.AppModele
import fr.scolia.mobile.app.ui.Chargeur
import fr.scolia.mobile.app.ui.Ligne
import fr.scolia.mobile.app.ui.MessageErreur
import fr.scolia.mobile.core.CibleCopiesEnvoi
import fr.scolia.mobile.core.Copies
import fr.scolia.mobile.core.FichierCopies
import fr.scolia.mobile.core.Lecture
import fr.scolia.mobile.core.LigneCopies
import fr.scolia.mobile.core.copiesAnnuler
import fr.scolia.mobile.core.copiesPrete
import fr.scolia.mobile.core.copiesRetiree
import fr.scolia.mobile.core.demanderCopies
import fr.scolia.mobile.core.deposerFichierCopies
import fr.scolia.mobile.core.detailCopies
import fr.scolia.mobile.core.fileCopies
import fr.scolia.mobile.core.mesCopies
import fr.scolia.mobile.core.optionsCopies
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext

private fun <T> lue(v: T): Lecture<T> = Lecture(v, false, System.currentTimeMillis())

private fun lireDocument(contexte: Context, uri: Uri): Pair<String, ByteArray> {
    val nom = contexte.contentResolver.query(uri, arrayOf(OpenableColumns.DISPLAY_NAME), null, null, null)?.use {
        if (it.moveToFirst()) it.getString(0) else null
    } ?: "photo.jpg"
    val octets = contexte.contentResolver.openInputStream(uri)!!.use { it.readBytes() }
    return nom to octets
}

/** Demander des copies, suivre les siennes, les retirer ; pour la personne désignée, la file et « prête ». */
@Composable
fun VueCopies(modele: AppModele) {
    val client = modele.client!!
    val portee = rememberCoroutineScope()
    var version by remember { mutableIntStateOf(0) }
    var message by remember { mutableStateOf<String?>(null) }
    var erreur by remember { mutableStateOf<String?>(null) }
    var ouverte by remember { mutableStateOf<String?>(null) }
    var occupe by remember { mutableStateOf(false) }

    fun agir(succes: String, bloc: suspend () -> Unit) {
        occupe = true
        erreur = null
        portee.launch {
            try {
                bloc()
                message = succes
            } catch (x: kotlinx.coroutines.CancellationException) {
                throw x
            } catch (x: Exception) {
                erreur = x.message
            }
            version++
            occupe = false
        }
    }

    message?.let { Card(Modifier.fillMaxWidth().testTag("copies-info")) { Text(it, Modifier.padding(16.dp)) } }
    MessageErreur(erreur)

    ouverte?.let { id ->
        TextButton(onClick = { ouverte = null }, modifier = Modifier.heightIn(min = 48.dp)) { Text("Retour aux copies") }
        Chargeur("copie-$id-$version", modele::sessionPerdue, { lue(client.detailCopies(id)) }) { d, _ ->
            Ligne("${d.numero} · ${Copies.libelleEtat(d.etat)}", d.objet ?: "")
            Text("${d.copiesTotal} copie(s) ${d.format.uppercase()} · pour le ${d.pourLe}" + (d.retraitLieu?.let { " · retrait : $it" } ?: ""))
            d.consigne?.let { Text("Consigne : $it") }
            d.documents.forEach { Text("${it.nom} (${it.pages} page(s))") }
            if ("retiree" in d.gestes) {
                Button(onClick = { agir("Retrait noté.") { client.copiesRetiree(id) } }, enabled = !occupe, modifier = Modifier.heightIn(min = 48.dp).testTag("copies-retiree")) { Text("J'ai retiré mes copies") }
            }
            if ("prete" in d.gestes) {
                Button(onClick = { agir("Prête : le demandeur est prévenu.") { client.copiesPrete(id) } }, enabled = !occupe, modifier = Modifier.heightIn(min = 48.dp).testTag("copies-prete")) { Text("Prête") }
            }
            if ("annuler" in d.gestes) {
                OutlinedButton(onClick = { agir("Demande annulée.") { client.copiesAnnuler(id) } }, enabled = !occupe, modifier = Modifier.heightIn(min = 48.dp).testTag("copies-annuler")) { Text("Annuler la demande") }
            }
        }
        return
    }

    Demander(modele, occupe, { m -> message = m; version++ }, { erreur = it })

    Chargeur("copies-mes-$version", modele::sessionPerdue, { lue(client.mesCopies()) }) { l, recharger ->
        Text("Mes copies", style = MaterialTheme.typography.titleMedium)
        if (l.isEmpty()) Text("Aucune demande de copies.")
        l.forEach { x -> LigneDeCopie(x) { ouverte = x.demandeId } }
        TextButton(onClick = recharger, modifier = Modifier.heightIn(min = 48.dp)) { Text("Actualiser") }
    }
    Chargeur("copies-file-$version", modele::sessionPerdue, {
        val o = client.optionsCopies()
        lue(if (o.mesSites.isEmpty()) null else client.fileCopies())
    }) { l, _ ->
        if (l != null) {
            Text("File d'impression de mon site", style = MaterialTheme.typography.titleMedium)
            if (l.isEmpty()) Text("Rien à imprimer.")
            l.forEach { x -> LigneDeCopie(x) { ouverte = x.demandeId } }
        }
    }
}

@Composable
private fun LigneDeCopie(x: LigneCopies, ouvrir: () -> Unit) {
    Column(Modifier.fillMaxWidth().clickable(role = Role.Button, onClick = ouvrir).testTag("copie-${x.demandeId}")) { Ligne(Copies.titre(x), Copies.detail(x)) }
    HorizontalDivider()
}

@Composable
private fun Demander(modele: AppModele, occupeParent: Boolean, onEnvoyee: (String) -> Unit, onErreur: (String?) -> Unit) {
    val client = modele.client!!
    val portee = rememberCoroutineScope()
    val contexte = LocalContext.current
    var fichiers by remember { mutableStateOf<List<FichierCopies>>(emptyList()) }
    var objet by remember { mutableStateOf("") }
    var pourLe by remember { mutableStateOf("") }
    var exemplaires by remember { mutableStateOf("") }
    var couleur by remember { mutableStateOf(false) }
    var rectoVerso by remember { mutableStateOf(true) }
    var agrafage by remember { mutableStateOf(false) }
    var choisies by remember { mutableStateOf<Set<String>>(emptySet()) }
    var envoi by remember { mutableStateOf(false) }
    var ouvert by remember { mutableStateOf(false) }

    val choisir = rememberLauncherForActivityResult(ActivityResultContracts.OpenDocument()) { uri ->
        if (uri == null) return@rememberLauncherForActivityResult
        envoi = true
        onErreur(null)
        portee.launch {
            try {
                val (nom, octets) = withContext(Dispatchers.IO) { lireDocument(contexte, uri) }
                Copies.refusFichier(nom, octets.size)?.let { throw IllegalStateException(it) }
                fichiers = fichiers + client.deposerFichierCopies(nom, octets)
            } catch (x: kotlinx.coroutines.CancellationException) {
                throw x
            } catch (x: Exception) {
                onErreur(x.message)
            }
            envoi = false
        }
    }

    if (!ouvert) {
        Button(onClick = { ouvert = true }, modifier = Modifier.heightIn(min = 48.dp).testTag("copies-demander")) { Text("Demander des copies") }
        return
    }
    Chargeur("copies-options", modele::sessionPerdue, { lue(client.optionsCopies()) }) { o, _ ->
        OutlinedButton(onClick = { choisir.launch(arrayOf("application/pdf", "image/jpeg", "image/png")) }, enabled = !envoi, modifier = Modifier.heightIn(min = 48.dp).testTag("copies-fichier")) {
            Text(if (envoi) "Envoi…" else "Ajouter un fichier ou une photo")
        }
        fichiers.forEach { f -> Text("${f.nom} · ${f.pages} page(s)") }
        OutlinedTextField(objet, { objet = it.take(Copies.MAX_OBJET) }, label = { Text("Titre") }, modifier = Modifier.fillMaxWidth().testTag("copies-objet"))
        OutlinedTextField(pourLe, { pourLe = it }, label = { Text("Pour le (AAAA-MM-JJ)") }, modifier = Modifier.fillMaxWidth().testTag("copies-pour-le"))
        o.cibles.forEach { c ->
            val cle = c.classeId ?: c.groupeId ?: c.libelle
            Row(verticalAlignment = Alignment.CenterVertically) {
                Checkbox(cle in choisies, { coche -> choisies = if (coche) choisies + cle else choisies - cle }, Modifier.testTag("copies-cible-$cle"))
                Text("${c.libelle} (${c.effectif})")
            }
        }
        if (choisies.isEmpty()) {
            OutlinedTextField(exemplaires, { exemplaires = it.filter(Char::isDigit).take(4) }, label = { Text("Nombre d'exemplaires") }, modifier = Modifier.fillMaxWidth().testTag("copies-exemplaires"))
        }
        listOf(
            Triple("En couleur", couleur) { v: Boolean -> couleur = v },
            Triple("Recto-verso", rectoVerso) { v: Boolean -> rectoVerso = v },
            Triple("Agrafer", agrafage) { v: Boolean -> agrafage = v },
        ).forEach { (libelle, valeur, changer) ->
            Row(Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.SpaceBetween, verticalAlignment = Alignment.CenterVertically) {
                Text(libelle)
                Switch(valeur, changer)
            }
        }
        Button(
            enabled = !envoi && !occupeParent,
            modifier = Modifier.heightIn(min = 48.dp).testTag("copies-envoyer"),
            onClick = {
                val cibles = o.cibles.filter { (it.classeId ?: it.groupeId ?: it.libelle) in choisies }
                    .map { CibleCopiesEnvoi(it.classeId, it.groupeId, it.effectif.coerceAtLeast(1)) }
                val d = Copies.composer(o.sites.firstOrNull()?.siteId, objet, fichiers, pourLe, cibles, exemplaires, couleur, rectoVerso, agrafage)
                d.fold(
                    onSuccess = { depot ->
                        envoi = true
                        onErreur(null)
                        portee.launch {
                            try {
                                val r = client.demanderCopies(depot)
                                fichiers = emptyList()
                                objet = ""
                                ouvert = false
                                onEnvoyee("Demande ${r.numero} envoyée" + if (r.validationRequise) " : la direction doit la valider." else ".")
                            } catch (x: kotlinx.coroutines.CancellationException) {
                                throw x
                            } catch (x: Exception) {
                                onErreur(x.message)
                            }
                            envoi = false
                        }
                    },
                    onFailure = { onErreur(it.message) },
                )
            },
        ) { Text("Envoyer la demande") }
    }
}
