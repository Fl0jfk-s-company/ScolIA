package fr.scolia.mobile.app.ecrans

import android.net.Uri
import android.provider.OpenableColumns
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.result.contract.ActivityResultContracts
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.Button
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
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.unit.dp
import fr.scolia.mobile.app.AppModele
import fr.scolia.mobile.app.ui.DIALOGUE_SECURISE
import fr.scolia.mobile.app.ui.MessageErreur
import fr.scolia.mobile.app.ui.MiseAJour
import fr.scolia.mobile.app.ui.Titre
import fr.scolia.mobile.core.ClassementScans
import fr.scolia.mobile.core.EleveLigne
import fr.scolia.mobile.core.ErreurApi
import fr.scolia.mobile.core.candidatsScan
import fr.scolia.mobile.core.listerEleves
import fr.scolia.mobile.core.rangerScan
import java.io.IOException
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext

// Documents (socle 7, L5 D11) : classer des scans dans les dossiers d'élèves. La « file à classer » est la sélection de la personne
// sur son appareil (le serveur n'a pas de file). L'élève est proposé d'après le nom du fichier, la personne vérifie, confirme, puis
// chaque dépôt passe par la route du dossier (`POST /eleves/{id}/documents`) : le serveur relit droit, portée, type réel et antivirus.
// Rien n'est gardé hors ligne ; ni conservation ni élimination ici.

val ecranClassementScans = EcranDeclare(ClassementScans.MODULE) { m, _, _ -> EcranClassementScans(m) }

private data class LigneScan(
    val cle: Int,
    val uri: Uri,
    val nom: String,
    val type: String?,
    val octets: Long,
    val eleve: EleveLigne? = null,
    val propose: Boolean = false,
    val erreur: String? = null,
    val rangee: Boolean = false,
    val refus: String? = null,
) {
    val prete get() = !rangee && erreur == null && eleve != null
}

private fun nomEtTaille(contexte: android.content.Context, uri: Uri): Pair<String, Long> {
    var nom = uri.lastPathSegment ?: "scan"
    var taille = -1L
    contexte.contentResolver.query(uri, arrayOf(OpenableColumns.DISPLAY_NAME, OpenableColumns.SIZE), null, null, null)?.use { c ->
        if (c.moveToFirst()) {
            c.getColumnIndex(OpenableColumns.DISPLAY_NAME).takeIf { it >= 0 }?.let { nom = c.getString(it) ?: nom }
            c.getColumnIndex(OpenableColumns.SIZE).takeIf { it >= 0 }?.let { if (!c.isNull(it)) taille = c.getLong(it) }
        }
    }
    return nom to taille
}

/**
 * Contenu du fichier, borné : un octet de trop suffit à le savoir trop lourd (sa taille n'est pas toujours annoncée).
 * `null` si le fichier n'est plus lisible (déplacé, supprimé, accès retiré, stockage en ligne injoignable) : la ligne le dit et
 * les autres continuent.
 */
private suspend fun lireScan(contexte: android.content.Context, uri: Uri): ByteArray? = withContext(Dispatchers.IO) {
    try {
        contexte.contentResolver.openInputStream(uri)?.use { ClassementScans.lireBorne(it) }
    } catch (e: IOException) {
        null
    } catch (e: SecurityException) {
        null
    }
}

@Composable
fun EcranClassementScans(modele: AppModele) {
    val portee = rememberCoroutineScope()
    val contexte = LocalContext.current
    var lignes by remember { mutableStateOf<List<LigneScan>>(emptyList()) }
    var intitule by remember { mutableStateOf(ClassementScans.TITRE_DEFAUT) }
    var tiroir by remember { mutableStateOf(ClassementScans.TIROIRS.first().first) }
    var message by remember { mutableStateOf<String?>(null) }
    var erreur by remember { mutableStateOf<String?>(null) }
    var envoi by remember { mutableStateOf(false) }
    var confirmer by remember { mutableStateOf(false) }
    var choix by remember { mutableStateOf<Int?>(null) }

    fun maj(cle: Int, f: (LigneScan) -> LigneScan) { lignes = lignes.map { if (it.cle == cle) f(it) else it } }

    val choisir = rememberLauncherForActivityResult(ActivityResultContracts.OpenMultipleDocuments()) { uris: List<Uri> ->
        if (uris.isEmpty()) return@rememberLauncherForActivityResult
        val debut = (lignes.maxOfOrNull { it.cle } ?: 0) + 1
        val place = (ClassementScans.FICHIERS_MAX - lignes.count { !it.rangee }).coerceAtLeast(0)
        message = if (uris.size > place) "Seuls ${ClassementScans.FICHIERS_MAX} fichiers au plus sont pris à la fois." else null
        val nouvelles = uris.take(place).mapIndexed { i, u ->
            val (nom, taille) = nomEtTaille(contexte, u)
            val type = ClassementScans.typeMime(nom, contexte.contentResolver.getType(u))
            LigneScan(debut + i, u, nom, type, taille, erreur = ClassementScans.erreurFichier(type, if (taille > Int.MAX_VALUE) Int.MAX_VALUE else taille.toInt().coerceAtLeast(1)))
        }
        lignes = lignes + nouvelles
        // Proposition de l'élève d'après le nom du fichier : une recherche par mot, un seul candidat reconnu ou aucun.
        nouvelles.filter { it.erreur == null }.forEach { l ->
            portee.launch {
                try {
                    val trouve = ClassementScans.proposer(l.nom, modele.client!!.candidatsScan(l.nom))
                    if (trouve != null) maj(l.cle) { if (it.eleve == null) it.copy(eleve = trouve, propose = true) else it }
                } catch (e: ErreurApi.NonAuthentifie) {
                    modele.sessionPerdue()
                } catch (e: CancellationException) {
                    throw e
                } catch (e: Exception) {
                    // Pas de proposition : la personne choisit l'élève elle-même.
                }
            }
        }
    }

    Column(Modifier.verticalScroll(rememberScrollState()), verticalArrangement = Arrangement.spacedBy(8.dp)) {
        Titre("Classer des scans")
        Text(
            "Choisissez vos fichiers numérisés : l'élève est proposé d'après le nom du fichier. Vérifiez, puis rangez dans les dossiers.",
            style = MaterialTheme.typography.bodySmall,
        )
        OutlinedTextField(
            intitule, { intitule = it.take(120) },
            label = { Text("Intitulé des pièces") },
            modifier = Modifier.fillMaxWidth().testTag("scans-intitule"),
        )
        Text("Tiroir du dossier", style = MaterialTheme.typography.titleSmall)
        Column(verticalArrangement = Arrangement.spacedBy(4.dp)) {
            ClassementScans.TIROIRS.forEach { (code, libelle) ->
                FilterChip(selected = tiroir == code, onClick = { tiroir = code }, label = { Text(libelle) }, modifier = Modifier.heightIn(min = 48.dp))
            }
        }
        OutlinedButton(
            onClick = { choisir.launch(ClassementScans.TYPES_ACCEPTES.toTypedArray()) },
            enabled = !envoi && lignes.count { !it.rangee } < ClassementScans.FICHIERS_MAX,
            modifier = Modifier.fillMaxWidth().heightIn(min = 48.dp).testTag("scans-choisir"),
        ) { Text("Choisir des fichiers (PDF, JPEG, PNG)") }
        message?.let { Text(it, style = MaterialTheme.typography.bodySmall) }
        MessageErreur(erreur)

        if (lignes.isNotEmpty()) {
            Text("Fichiers à ranger", style = MaterialTheme.typography.titleMedium)
            lignes.forEach { l ->
                Column(Modifier.fillMaxWidth(), verticalArrangement = Arrangement.spacedBy(4.dp)) {
                    Text(l.nom, style = MaterialTheme.typography.bodyLarge)
                    val etat = when {
                        l.rangee -> ClassementScans.RAPPORT_DEPOSE
                        l.refus != null -> "Refusé : ${l.refus}"
                        else -> ClassementScans.etat(l.eleve, l.propose, l.erreur)
                    }
                    Text(
                        (l.eleve?.let { ClassementScans.nomComplet(it) + (it.classe?.let { c -> " ($c)" } ?: "") + " — " } ?: "") + etat,
                        style = MaterialTheme.typography.bodyMedium,
                        color = if (l.erreur != null || l.refus != null) MaterialTheme.colorScheme.error else MaterialTheme.colorScheme.onSurfaceVariant,
                    )
                    if (!l.rangee) {
                        Column {
                            if (l.erreur == null) {
                                OutlinedButton(
                                    onClick = { choix = l.cle },
                                    enabled = !envoi,
                                    modifier = Modifier.heightIn(min = 48.dp),
                                ) { Text(if (l.eleve == null) "Choisir l'élève" else "Changer d'élève") }
                            }
                            TextButton(
                                onClick = { lignes = lignes.filterNot { it.cle == l.cle } },
                                enabled = !envoi,
                                modifier = Modifier.heightIn(min = 48.dp),
                            ) { Text("Retirer de la liste") }
                        }
                    }
                }
                HorizontalDivider()
            }
            Button(
                onClick = { erreur = null; confirmer = true },
                enabled = !envoi && lignes.any { it.prete },
                modifier = Modifier.fillMaxWidth().heightIn(min = 48.dp).testTag("scans-ranger"),
            ) { Text("Ranger dans les dossiers") }
        }
    }

    if (confirmer) {
        val n = lignes.count { it.prete }
        AlertDialog(
            onDismissRequest = { confirmer = false },
            properties = DIALOGUE_SECURISE,
            title = { Text("Ranger les scans ?") },
            text = { Text(ClassementScans.phraseConfirmation(n) + " Les autres lignes ne partent pas. Un dépôt est tracé au dossier de l'élève.") },
            confirmButton = {
                TextButton(onClick = {
                    confirmer = false
                    envoi = true
                    erreur = null
                    val tiroirChoisi = tiroir
                    val intituleChoisi = intitule
                    portee.launch {
                        var ok = 0
                        var ko = 0
                        try {
                            for (l in lignes.filter { it.prete }) {
                                val eleve = l.eleve ?: continue
                                val type = l.type ?: continue
                                val octets = lireScan(contexte, l.uri)
                                val refus = if (octets == null) "fichier illisible" else ClassementScans.erreurFichier(type, octets.size)
                                if (octets == null || refus != null) {
                                    maj(l.cle) { it.copy(refus = refus) }
                                    ko++
                                    continue
                                }
                                try {
                                    val corps = ClassementScans.corps(intituleChoisi, l.nom, tiroirChoisi, type, octets)
                                    modele.cles.executer(ClassementScans.intention(eleve.id, l.nom, octets.contentHashCode(), tiroirChoisi)) { k ->
                                        modele.client!!.rangerScan(eleve.id, corps, k)
                                    }
                                    maj(l.cle) { it.copy(rangee = true, refus = null) }
                                    ok++
                                } catch (e: ErreurApi.NonAuthentifie) {
                                    modele.sessionPerdue()
                                    return@launch
                                } catch (e: ErreurApi.AppliTropAncienne) {
                                    MiseAJour.exiger(e.message)
                                    return@launch
                                } catch (e: CancellationException) {
                                    throw e
                                } catch (e: ErreurApi.HorsLigne) {
                                    maj(l.cle) { it.copy(refus = ClassementScans.COUPURE) }
                                    ko++
                                } catch (e: ErreurApi.Interdit) {
                                    maj(l.cle) { it.copy(refus = "vous ne pouvez pas déposer dans ce dossier") }
                                    ko++
                                } catch (e: Exception) {
                                    maj(l.cle) { it.copy(refus = e.message ?: "dépôt impossible") }
                                    ko++
                                }
                            }
                            message = ClassementScans.phraseBilan(ok, ko)
                        } finally {
                            envoi = false
                        }
                    }
                }) { Text("Ranger") }
            },
            dismissButton = { TextButton(onClick = { confirmer = false }) { Text("Annuler") } },
        )
    }

    choix?.let { cle ->
        lignes.firstOrNull { it.cle == cle }?.let { l ->
            ChoixEleveScan(
                modele, l.nom,
                surChoix = { e -> maj(cle) { it.copy(eleve = e, propose = false, refus = null) }; choix = null },
                fermer = { choix = null },
            )
        }
    }
}

/** Recherche d'un élève par nom (au moins deux caractères) : la liste est celle de ma portée, le serveur juge. */
@Composable
private fun ChoixEleveScan(modele: AppModele, fichier: String, surChoix: (EleveLigne) -> Unit, fermer: () -> Unit) {
    var terme by remember { mutableStateOf(ClassementScans.termesDeRecherche(fichier).firstOrNull().orEmpty()) }
    var resultats by remember { mutableStateOf<List<EleveLigne>>(emptyList()) }
    var indispo by remember { mutableStateOf<String?>(null) }
    LaunchedEffect(terme) {
        indispo = null
        if (terme.trim().codePointCount(0, terme.trim().length) < 2) { resultats = emptyList(); return@LaunchedEffect }
        try {
            resultats = modele.client!!.listerEleves(terme).eleves
        } catch (e: ErreurApi.NonAuthentifie) {
            modele.sessionPerdue()
        } catch (e: CancellationException) {
            throw e
        } catch (e: Exception) {
            resultats = emptyList()
            indispo = "La recherche n'a pas pu aboutir."
        }
    }
    AlertDialog(
        onDismissRequest = fermer,
        properties = DIALOGUE_SECURISE,
        title = { Text("Choisir l'élève") },
        text = {
            Column(Modifier.verticalScroll(rememberScrollState()), verticalArrangement = Arrangement.spacedBy(4.dp)) {
                Text(fichier, style = MaterialTheme.typography.bodySmall)
                OutlinedTextField(terme, { terme = it }, label = { Text("Nom ou prénom (2 lettres au moins)") }, modifier = Modifier.fillMaxWidth())
                indispo?.let { Text(it) }
                resultats.forEach { e ->
                    TextButton(onClick = { surChoix(e) }, modifier = Modifier.fillMaxWidth().heightIn(min = 48.dp)) {
                        Text(ClassementScans.nomComplet(e) + (e.classe?.let { " ($it)" } ?: ""))
                    }
                }
            }
        },
        confirmButton = {},
        dismissButton = { TextButton(onClick = fermer) { Text("Fermer") } },
    )
}
