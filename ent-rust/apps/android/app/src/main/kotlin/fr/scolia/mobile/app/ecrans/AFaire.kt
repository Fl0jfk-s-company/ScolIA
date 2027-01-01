package fr.scolia.mobile.app.ecrans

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
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.unit.dp
import fr.scolia.mobile.app.AppModele
import fr.scolia.mobile.app.ui.Chargeur
import fr.scolia.mobile.app.ui.DIALOGUE_SECURISE
import fr.scolia.mobile.app.ui.Ligne
import fr.scolia.mobile.app.ui.MessageErreur
import fr.scolia.mobile.app.ui.MiseAJour
import fr.scolia.mobile.app.ui.Titre
import fr.scolia.mobile.core.AFaire
import fr.scolia.mobile.core.ApercuAFaire
import fr.scolia.mobile.core.ErreurApi
import fr.scolia.mobile.core.Lecture
import fr.scolia.mobile.core.MODULE_A_FAIRE
import fr.scolia.mobile.core.Profil
import fr.scolia.mobile.core.TacheAFaire
import fr.scolia.mobile.core.aFaire
import fr.scolia.mobile.core.apercuAFaire
import fr.scolia.mobile.core.executerAFaire
import fr.scolia.mobile.core.fileAFaire
import fr.scolia.mobile.core.mesFilesAFaire
import fr.scolia.mobile.core.prendreAFaire
import fr.scolia.mobile.core.relacherAFaire
import kotlinx.coroutines.launch

/**
 * « À faire » (socle 29) : mes démarches (tri, titres et droits décidés par le serveur) avec l'action en deux gestes
 * (aperçu, puis confirmation), et pour le personnel « Mes files » (prendre ou relâcher une tâche). Rien en cache hors ligne.
 */
@Composable
fun EcranAFaire(modele: AppModele, profil: Profil) {
    var fileOuverte by rememberSaveable { mutableStateOf<String?>(null) }
    val code = fileOuverte
    if (code != null) {
        FileOuverte(modele, code) { fileOuverte = null }
        return
    }
    Column(Modifier.verticalScroll(rememberScrollState()), verticalArrangement = Arrangement.spacedBy(8.dp)) {
        Titre("À faire")
        MesTaches(modele)
        if (profil == Profil.PERSONNEL) MesFiles(modele) { fileOuverte = it }
    }
}

@Composable
private fun MesTaches(modele: AppModele) {
    val client = modele.client!!
    var ouverte by remember { mutableStateOf<TacheAFaire?>(null) }
    Chargeur("afaire", modele::sessionPerdue, { Lecture(client.aFaire(), false, System.currentTimeMillis()) }) { l, recharger ->
        Text(AFaire.resume(l), Modifier.testTag("afaire-resume"))
        l.mention?.let { Text(it, color = MaterialTheme.colorScheme.onSurfaceVariant) }
        l.taches.forEach { t ->
            Ligne(t.titre, AFaire.detail(t), modifier = Modifier.testTag("afaire-${t.id}"))
            if (AFaire.estCarte(t)) {
                OutlinedButton({ ouverte = t }, Modifier.heightIn(min = 48.dp).testTag("afaire-agir-${t.id}")) { Text(t.action?.libelle?.ifBlank { "Voir" } ?: "Voir") }
            } else if (t.nature != AFaire.NATURE_PIECE) AFaire.libelleLien(t)?.let { Text("$it (à ouvrir sur le web)", style = MaterialTheme.typography.bodySmall) }
            HorizontalDivider()
        }
        // Les pièces demandées se déposent ici même.
        if (l.taches.any { it.nature == AFaire.NATURE_PIECE }) SectionPiecesDossier(modele)
        ouverte?.let { t -> ActionDialogue(modele, t, { ouverte = null }) { ouverte = null; recharger() } }
    }
}

/** Aperçu puis confirmation : jamais d'action sans avoir lu ce qui va se passer. */
@Composable
private fun ActionDialogue(modele: AppModele, t: TacheAFaire, fermer: () -> Unit, fait: () -> Unit) {
    val client = modele.client!!
    var apercu by remember(t.id) { mutableStateOf<ApercuAFaire?>(null) }
    var decision by remember(t.id) { mutableStateOf<String?>(null) }
    var motif by remember(t.id) { mutableStateOf("") }
    var erreur by remember(t.id) { mutableStateOf<String?>(null) }
    var envoi by remember(t.id) { mutableStateOf(false) }
    val portee = rememberCoroutineScope()
    LaunchedEffect(t.id) {
        try {
            apercu = client.apercuAFaire(t.id)
        } catch (e: ErreurApi.NonAuthentifie) {
            modele.sessionPerdue()
        } catch (e: ErreurApi.AppliTropAncienne) {
            MiseAJour.exiger(e.message)
        } catch (e: kotlinx.coroutines.CancellationException) {
            throw e
        } catch (e: Exception) {
            erreur = e.message
        }
    }
    val a = apercu
    AlertDialog(
        properties = DIALOGUE_SECURISE,
        onDismissRequest = { if (!envoi) fermer() },
        title = { Text(t.titre) },
        text = {
            Column(verticalArrangement = Arrangement.spacedBy(4.dp)) {
                if (a == null && erreur == null) Text("Chargement…")
                a?.let {
                    Text(it.texte)
                    it.champs.forEach { c ->
                        if (c.choix.isNotEmpty()) {
                            Text(c.libelle + if (c.obligatoire) " *" else "")
                            c.choix.forEach { v ->
                                FilterChip(selected = decision == v, onClick = { decision = v }, label = { Text(v) }, modifier = Modifier.heightIn(min = 48.dp).testTag("afaire-choix-$v"))
                            }
                        } else {
                            OutlinedTextField(motif, { motif = it.take(500) }, Modifier.fillMaxWidth().testTag("afaire-motif"), label = { Text(c.libelle + if (c.obligatoire) " *" else "") })
                        }
                    }
                }
                MessageErreur(erreur)
            }
        },
        confirmButton = {
            TextButton(
                enabled = a != null && !envoi && AFaire.peutConfirmer(a, decision, motif),
                modifier = Modifier.testTag("afaire-confirmer"),
                onClick = {
                    val ap = a ?: return@TextButton
                    envoi = true
                    portee.launch {
                        erreur = null
                        try {
                            val corps = AFaire.execution(ap, decision, motif)
                            modele.cles.executer("afaire:${t.id}:${corps.decision}") { k -> client.executerAFaire(t.id, corps, k) }
                            fait()
                        } catch (e: ErreurApi.NonAuthentifie) {
                            modele.sessionPerdue()
                        } catch (e: ErreurApi.AppliTropAncienne) {
                            MiseAJour.exiger(e.message)
                        } catch (e: kotlinx.coroutines.CancellationException) {
                            throw e
                        } catch (e: Exception) {
                            erreur = e.message
                        } finally {
                            envoi = false
                        }
                    }
                },
            ) { Text("Confirmer") }
        },
        dismissButton = { TextButton(enabled = !envoi, onClick = fermer) { Text("Fermer") } },
    )
}

@Composable
private fun MesFiles(modele: AppModele, ouvrir: (String) -> Unit) {
    val client = modele.client!!
    Chargeur("afaire-files", modele::sessionPerdue, { Lecture(client.mesFilesAFaire(), false, System.currentTimeMillis()) }) { f, _ ->
        if (f.tuiles.isNotEmpty()) Titre("Mes files")
        f.tuiles.forEach { t ->
            Ligne(t.libelle, AFaire.resumeTuile(t), modifier = Modifier.testTag("afaire-file-${t.code}"))
            OutlinedButton({ ouvrir(t.code) }, Modifier.heightIn(min = 48.dp).testTag("afaire-ouvrir-${t.code}")) { Text("Ouvrir la file") }
        }
    }
}

@Composable
private fun FileOuverte(modele: AppModele, code: String, retour: () -> Unit) {
    val client = modele.client!!
    var erreur by remember(code) { mutableStateOf<String?>(null) }
    val portee = rememberCoroutineScope()
    Column(Modifier.verticalScroll(rememberScrollState()), verticalArrangement = Arrangement.spacedBy(8.dp)) {
        OutlinedButton(retour, Modifier.testTag("afaire-retour")) { Text("Retour") }
        MessageErreur(erreur)
        Chargeur("afaire-file-$code", modele::sessionPerdue, { Lecture(client.fileAFaire(code), false, System.currentTimeMillis()) }) { f, recharger ->
            Titre(f.libelle)
            f.taches.forEach { t ->
                Ligne(t.titre, AFaire.detailFile(t), modifier = Modifier.testTag("afaire-tache-${t.id}"))
                val geste: suspend () -> Unit = {
                    erreur = null
                    try {
                        if (AFaire.peutRelacher(t)) {
                            modele.cles.executer("afaire-relacher:${t.id}") { k -> client.relacherAFaire(t.id, k) }
                        } else {
                            modele.cles.executer("afaire-prendre:${t.id}") { k -> client.prendreAFaire(t.id, "decider", k) }
                        }
                        recharger()
                    } catch (e: ErreurApi.NonAuthentifie) {
                        modele.sessionPerdue()
                    } catch (e: ErreurApi.AppliTropAncienne) {
                        MiseAJour.exiger(e.message)
                    } catch (e: kotlinx.coroutines.CancellationException) {
                        throw e
                    } catch (e: Exception) {
                        erreur = e.message
                        recharger()
                    }
                }
                if (AFaire.peutRelacher(t) || AFaire.peutPrendre(t)) {
                    Button({ portee.launch { geste() } }, Modifier.heightIn(min = 48.dp).testTag("afaire-prise-${t.id}")) {
                        Text(if (AFaire.peutRelacher(t)) "Relâcher" else "Prendre en charge")
                    }
                }
                HorizontalDivider()
            }
        }
    }
}

/** Écran du module (registre). */
val ecranAFaire = EcranDeclare(MODULE_A_FAIRE) { m, c, _ -> EcranAFaire(m, c.espace.profil) }
