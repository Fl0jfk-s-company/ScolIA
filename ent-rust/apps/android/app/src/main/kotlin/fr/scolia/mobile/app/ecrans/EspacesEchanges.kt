package fr.scolia.mobile.app.ecrans

import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.result.contract.ActivityResultContracts
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.Card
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
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.unit.dp
import fr.scolia.mobile.app.AppModele
import fr.scolia.mobile.app.ui.Chargeur
import fr.scolia.mobile.app.ui.MessageErreur
import fr.scolia.mobile.app.ui.Titre
import fr.scolia.mobile.core.CommentaireEspace
import fr.scolia.mobile.core.Echanges
import fr.scolia.mobile.core.ErreurApi
import fr.scolia.mobile.core.Lecture
import fr.scolia.mobile.core.MODULE_CASIER
import fr.scolia.mobile.core.Profil
import fr.scolia.mobile.core.ResultatEspace
import fr.scolia.mobile.core.casierRecu
import fr.scolia.mobile.core.commentairesEspace
import fr.scolia.mobile.core.commenterEspace
import fr.scolia.mobile.core.octetsPortfolio
import fr.scolia.mobile.core.octetsRemise
import fr.scolia.mobile.core.portfolio
import fr.scolia.mobile.core.rechercherEspaces
import fr.scolia.mobile.core.reglerPortfolio
import fr.scolia.mobile.core.repondrePortfolio
import fr.scolia.mobile.core.retirerCommentaireEspace
import fr.scolia.mobile.core.retirerDuPortfolio
import fr.scolia.mobile.core.signalerEspace
import fr.scolia.mobile.core.verserAuPortfolio
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext

/** Lance une action et dit son issue ; les erreurs du serveur sont dites telles quelles. */
@Composable
private fun rememberAction(modele: AppModele, apres: () -> Unit): Triple<String?, String?, (suspend () -> String) -> Unit> {
    val portee = rememberCoroutineScope()
    var message by remember { mutableStateOf<String?>(null) }
    var erreur by remember { mutableStateOf<String?>(null) }
    var occupe by remember { mutableStateOf(false) }
    val lancer: (suspend () -> String) -> Unit = lancer@{ action ->
        if (occupe) return@lancer
        occupe = true
        message = null
        erreur = null
        portee.launch {
            try {
                message = action()
                apres()
            } catch (e: kotlinx.coroutines.CancellationException) {
                throw e
            } catch (e: fr.scolia.mobile.core.ErreurApi.NonAuthentifie) {
                modele.sessionPerdue()
            } catch (e: Exception) {
                erreur = e.message ?: "L'action a échoué."
            } finally {
                occupe = false
            }
        }
    }
    return Triple(message, erreur, lancer)
}

/** Un refus du serveur se lit comme une rubrique absente ; une panne ou une session perdue reste une erreur. */
private suspend fun <T> siPermis(lire: suspend () -> T): T? = try {
    lire()
} catch (_: ErreurApi.Interdit) {
    null
} catch (_: ErreurApi.Introuvable) {
    null
}

/** Recherche par nom dans ce que je peux ouvrir. */
@Composable
fun RechercheEspaces(modele: AppModele, ouvrir: (ResultatEspace) -> Unit) {
    val client = modele.client!!
    var saisie by remember { mutableStateOf("") }
    var trouves by remember { mutableStateOf<List<ResultatEspace>?>(null) }
    val (_, erreur, lancer) = rememberAction(modele) {}
    OutlinedTextField(value = saisie, onValueChange = { saisie = it; trouves = null }, label = { Text("Chercher un document ou un dossier") }, singleLine = true, modifier = Modifier.fillMaxWidth().testTag("espace-recherche"))
    OutlinedButton(onClick = {
        if (saisie.trim().length >= 2) lancer { trouves = client.rechercherEspaces(saisie); "" }
    }, modifier = Modifier.heightIn(min = 48.dp)) { Text("Chercher") }
    MessageErreur(erreur)
    trouves?.let { l ->
        if (l.isEmpty()) Text("Rien de ce nom dans ce que vous pouvez ouvrir.")
        l.forEach { r ->
            TextButton(onClick = { ouvrir(r) }, modifier = Modifier.heightIn(min = 48.dp)) {
                Text((if (r.dossier) "${r.nom}/" else r.nom) + " · " + r.espaceLibelle)
            }
        }
    }
}

/** Commentaires d'un document : lire, répondre, retirer le sien, signaler. */
@Composable
fun FenetreCommentaires(modele: AppModele, elementId: String, nom: String, fermer: () -> Unit) {
    val client = modele.client!!
    var version by remember { mutableIntStateOf(0) }
    var texte by remember { mutableStateOf("") }
    var reponseA by remember { mutableStateOf<CommentaireEspace?>(null) }
    var aSignaler by remember { mutableStateOf<Pair<String, String>?>(null) }
    val (message, erreur, lancer) = rememberAction(modele) { version++ }
    AlertDialog(
        onDismissRequest = fermer,
        title = { Text("Commentaires · $nom") },
        text = {
            Column(Modifier.verticalScroll(rememberScrollState()), verticalArrangement = Arrangement.spacedBy(8.dp)) {
                message?.takeIf { it.isNotEmpty() }?.let { Text(it) }
                MessageErreur(erreur)
                Chargeur("commentaires-$elementId-$version", modele::sessionPerdue, {
                    Lecture(client.commentairesEspace(elementId), false, System.currentTimeMillis())
                }) { fil, _ ->
                    if (fil.commentaires.isEmpty()) Text("Aucun commentaire.")
                    Echanges.ordonner(fil.commentaires).forEach { c ->
                        Column(Modifier.padding(start = if (c.parentId != null) 24.dp else 0.dp)) {
                            Text(c.auteurNom, style = MaterialTheme.typography.titleSmall)
                            Text(Echanges.texte(c))
                            Row {
                                if (fil.peutCommenter) TextButton(onClick = { reponseA = c }, modifier = Modifier.heightIn(min = 48.dp)) { Text("Répondre") }
                                if (c.aMoi && c.etat == "visible") TextButton(onClick = {
                                    lancer { client.retirerCommentaireEspace(c.id); "Commentaire retiré. Les animateurs peuvent encore le lire." }
                                }, modifier = Modifier.heightIn(min = 48.dp)) { Text("Retirer") }
                                if (!c.aMoi && c.etat == "visible") TextButton(onClick = { aSignaler = "commentaire" to c.id }, modifier = Modifier.heightIn(min = 48.dp)) { Text("Signaler") }
                            }
                        }
                    }
                    if (fil.peutCommenter) {
                        reponseA?.let { TextButton(onClick = { reponseA = null }) { Text("En réponse à ${it.auteurNom} (annuler)") } }
                        OutlinedTextField(value = texte, onValueChange = { texte = it.take(1000) }, label = { Text("Votre commentaire, visible avec votre nom") }, modifier = Modifier.fillMaxWidth().testTag("commentaire-texte"))
                        TextButton(onClick = {
                            val t = texte.trim()
                            val parent = reponseA?.id
                            if (t.isNotEmpty()) lancer {
                                modele.cles.executer("espace-commentaire:$elementId:${parent.orEmpty()}:$t") { k -> client.commenterEspace(elementId, t, parent, k) }
                                texte = ""
                                reponseA = null
                                "Commentaire publié."
                            }
                        }, modifier = Modifier.heightIn(min = 48.dp)) { Text("Publier") }
                    } else if (!fil.ouverts) {
                        Text("Les commentaires sont fermés dans cet espace.")
                    }
                }
                TextButton(onClick = { aSignaler = "element" to elementId }, modifier = Modifier.heightIn(min = 48.dp)) { Text("Signaler ce document") }
                aSignaler?.let { (cible, id) ->
                    Text("Motif du signalement. Le 3018 et le 119 sont gratuits.")
                    Echanges.MOTIFS.forEach { (code, libelle) ->
                        TextButton(onClick = {
                            aSignaler = null
                            lancer { client.signalerEspace(cible, id, code); "Signalement envoyé." }
                        }, modifier = Modifier.heightIn(min = 48.dp)) { Text(libelle) }
                    }
                    TextButton(onClick = { aSignaler = null }, modifier = Modifier.heightIn(min = 48.dp)) { Text("Annuler") }
                }
            }
        },
        confirmButton = { TextButton(onClick = fermer) { Text("Fermer") } },
    )
}

/** Casier (ce qu'on m'a remis) et portfolio, pour l'élève ; ce qui est montré, pour la famille. */
@Composable
fun EcranCasier(modele: AppModele, profil: Profil) {
    val client = modele.client!!
    val contexte = LocalContext.current
    var version by remember { mutableIntStateOf(0) }
    var aEnregistrer by remember { mutableStateOf<(suspend () -> Pair<String, ByteArray>)?>(null) }
    var verser by remember { mutableStateOf(false) }
    val (message, erreur, lancer) = rememberAction(modele) { version++ }
    val enregistrer = rememberLauncherForActivityResult(ActivityResultContracts.CreateDocument("*/*")) { uri ->
        val lire = aEnregistrer
        aEnregistrer = null
        if (uri == null || lire == null) return@rememberLauncherForActivityResult
        lancer {
            val (nom, octets) = lire()
            withContext(Dispatchers.IO) { contexte.contentResolver.openOutputStream(uri)!!.use { it.write(octets) } }
            "« $nom » enregistré."
        }
    }
    fun telecharger(nom: String, lire: suspend () -> Pair<String, ByteArray>) {
        aEnregistrer = lire
        enregistrer.launch(nom)
    }
    Column(Modifier.verticalScroll(rememberScrollState()), verticalArrangement = Arrangement.spacedBy(8.dp)) {
        Titre("Casier et portfolio")
        message?.let { Text(it) }
        MessageErreur(erreur)
        Chargeur("casier-$version", modele::sessionPerdue, {
            val qui: List<Pair<String?, String>> =
                if (profil == Profil.FAMILLE) client.mesEnfants().map { it.id to it.prenom } else listOf(null to "")
            val tout = qui.map { (id, prenom) ->
                Triple(id to prenom, siPermis { client.casierRecu(id) }.orEmpty(), siPermis { client.portfolio(id) })
            }
            Lecture(tout, false, System.currentTimeMillis())
        }) { tout, _ ->
            tout.forEach { (qui, remises, portfolio) ->
                val (enfant, prenom) = qui
                Text(if (enfant == null) "Mon casier" else "Remis à $prenom", style = MaterialTheme.typography.titleMedium)
                if (remises.isEmpty()) Text("Rien pour l'instant.")
                remises.forEach { r ->
                    Card(Modifier.fillMaxWidth().testTag("remise-${r.remiseId}")) {
                        Column(Modifier.padding(16.dp)) {
                            Text(r.nom, style = MaterialTheme.typography.titleSmall)
                            Text("De ${r.deNom}" + (r.consigne?.let { " · $it" } ?: ""))
                            if (r.retire) Text("Retiré par l'expéditeur.")
                            else TextButton(onClick = { telecharger(r.nom) { client.octetsRemise(r.remiseId, enfant) } }, modifier = Modifier.heightIn(min = 48.dp)) { Text("Enregistrer") }
                        }
                    }
                }
                if (portfolio == null) return@forEach
                Text(if (enfant == null) "Mon portfolio" else "Portfolio de $prenom", style = MaterialTheme.typography.titleMedium)
                portfolio.propositions.forEach { q ->
                    Card(Modifier.fillMaxWidth()) {
                        Column(Modifier.padding(16.dp)) {
                            Text("${q.deNom} vous propose de garder « ${q.nom} »." + (q.message?.let { " « $it »" } ?: ""))
                            Row {
                                TextButton(onClick = { lancer { client.repondrePortfolio(q.id, true); "Ajouté, visible de vous seul." } }) { Text("Ajouter") }
                                TextButton(onClick = { lancer { client.repondrePortfolio(q.id, false); "Proposition déclinée." } }) { Text("Non merci") }
                            }
                        }
                    }
                }
                if (portfolio.elements.isEmpty()) Text("Rien pour l'instant.")
                portfolio.elements.forEach { t ->
                    Card(Modifier.fillMaxWidth()) {
                        Column(Modifier.padding(16.dp)) {
                            Text(t.titre, style = MaterialTheme.typography.titleSmall)
                            t.matiere?.let { Text(it) }
                            TextButton(onClick = { telecharger(t.titre) { client.octetsPortfolio(t.id, enfant) } }, modifier = Modifier.heightIn(min = 48.dp)) { Text("Enregistrer") }
                            if (enfant == null) {
                                Echanges.VISIBILITES.forEach { (code, libelle) ->
                                    TextButton(onClick = { lancer { client.reglerPortfolio(t, code); "Enregistré." } }, modifier = Modifier.heightIn(min = 48.dp)) {
                                        Text((if (t.visibilite == code) "✓ " else "") + libelle)
                                    }
                                }
                                TextButton(onClick = { lancer { client.retirerDuPortfolio(t.id); "Retiré du portfolio." } }, modifier = Modifier.heightIn(min = 48.dp)) { Text("Retirer") }
                            }
                        }
                    }
                }
                if (enfant == null) OutlinedButton(onClick = { verser = true }, modifier = Modifier.heightIn(min = 48.dp)) { Text("Ajouter un travail") }
            }
        }
    }
    if (verser) {
        AlertDialog(
            onDismissRequest = { verser = false },
            title = { Text("Ajouter un travail") },
            text = {
                Column(Modifier.verticalScroll(rememberScrollState())) {
                    RechercheEspaces(modele) { r ->
                        if (!r.dossier) {
                            verser = false
                            lancer { client.verserAuPortfolio(r.id, r.nom); "Ajouté au portfolio, visible de vous seul." }
                        }
                    }
                }
            },
            confirmButton = { TextButton(onClick = { verser = false }) { Text("Fermer") } },
        )
    }
}

val ecranCasier = EcranDeclare(MODULE_CASIER) { m, c, _ -> EcranCasier(m, c.espace.profil) }
