package fr.scolia.mobile.app.ecrans

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedButton
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.unit.dp
import fr.scolia.mobile.app.AppModele
import fr.scolia.mobile.app.ui.MessageErreur
import fr.scolia.mobile.core.CollegueEspace
import fr.scolia.mobile.core.DetailEspace
import fr.scolia.mobile.core.ErreurApi
import fr.scolia.mobile.core.Espaces
import fr.scolia.mobile.core.FichierEspace
import fr.scolia.mobile.core.LigneCorbeille
import fr.scolia.mobile.core.VersionFichier
import fr.scolia.mobile.core.ajouterMembreEspace
import fr.scolia.mobile.core.colleguesEspace
import fr.scolia.mobile.core.corbeilleEspace
import fr.scolia.mobile.core.detailEspace
import fr.scolia.mobile.core.restaurerCorbeilleEspace
import fr.scolia.mobile.core.restaurerVersionEspace
import fr.scolia.mobile.core.retirerMembreEspace
import fr.scolia.mobile.core.versionsFichierEspace
import kotlinx.coroutines.launch

/** Charge une liste pour une fenêtre ; `null` tant qu'elle n'est pas arrivée. */
@Composable
private fun <T> charge(modele: AppModele, cle: Any, action: suspend () -> T): Pair<T?, String?> {
    var valeur by remember(cle) { mutableStateOf<T?>(null) }
    var erreur by remember(cle) { mutableStateOf<String?>(null) }
    LaunchedEffect(cle) {
        try {
            valeur = action()
        } catch (e: kotlinx.coroutines.CancellationException) {
            throw e
        } catch (e: ErreurApi.NonAuthentifie) {
            modele.sessionPerdue()
        } catch (e: Exception) {
            erreur = e.message ?: "Lecture impossible."
        }
    }
    return valeur to erreur
}

@Composable
private fun Fenetre(titre: String, fermer: () -> Unit, contenu: @Composable () -> Unit) {
    AlertDialog(
        onDismissRequest = fermer,
        title = { Text(titre) },
        text = { Column(Modifier.verticalScroll(rememberScrollState()), verticalArrangement = Arrangement.spacedBy(8.dp)) { contenu() } },
        confirmButton = { TextButton(onClick = fermer) { Text("Fermer") } },
    )
}

@Composable
fun FenetreVersions(
    modele: AppModele,
    f: FichierEspace,
    peutEcrire: Boolean,
    fermer: () -> Unit,
    enregistrer: (VersionFichier) -> Unit,
    restaurer: (VersionFichier) -> Unit,
) {
    val (versions, erreur) = charge(modele, f.id) { modele.client!!.versionsFichierEspace(f.id) }
    Fenetre("Versions de « ${f.nom} »", fermer) {
        MessageErreur(erreur)
        if (versions == null && erreur == null) Text("Un instant…")
        versions?.forEach { v ->
            Text("Version ${v.numero}" + (if (v.courante) " (actuelle)" else ""), style = MaterialTheme.typography.titleSmall)
            Text("${v.auteurNom} · ${Espaces.tailleLisible(v.taille)}", color = MaterialTheme.colorScheme.onSurfaceVariant)
            if (v.etat == "disponible") {
                Row {
                    TextButton(onClick = { enregistrer(v) }, modifier = Modifier.heightIn(min = 48.dp)) { Text("Enregistrer") }
                    if (peutEcrire && !v.courante) TextButton(onClick = { restaurer(v) }, modifier = Modifier.heightIn(min = 48.dp)) { Text("Revenir à cette version") }
                }
            }
        }
    }
}

@Composable
fun FenetreCorbeille(modele: AppModele, espaceId: String, version: Int, fermer: () -> Unit, restaurer: (LigneCorbeille) -> Unit) {
    val (lignes, erreur) = charge(modele, "$espaceId-$version") { modele.client!!.corbeilleEspace(espaceId) }
    Fenetre("Corbeille", fermer) {
        MessageErreur(erreur)
        if (lignes == null && erreur == null) Text("Un instant…")
        if (lignes?.isEmpty() == true) Text("La corbeille est vide.")
        lignes?.forEach { l ->
            Text(l.nom + if (l.genre == "dossier") "/" else "", style = MaterialTheme.typography.titleSmall)
            Text("Effacé définitivement le ${l.purgeLe.take(10)}", color = MaterialTheme.colorScheme.onSurfaceVariant)
            TextButton(onClick = { restaurer(l) }, modifier = Modifier.heightIn(min = 48.dp)) { Text("Restaurer") }
        }
        Text("Vider la corbeille se fait sur le site.", color = MaterialTheme.colorScheme.onSurfaceVariant)
    }
}

private val ROLES = listOf("lecteur" to "Lecteur", "contributeur" to "Contributeur", "animateur" to "Animateur")

@Composable
fun FenetreMembres(
    modele: AppModele,
    espaceId: String,
    version: Int,
    fermer: () -> Unit,
    agir: (String, suspend () -> Unit) -> Unit,
    quitter: () -> Unit,
) {
    val client = modele.client!!
    val portee = rememberCoroutineScope()
    val (detail, erreur) = charge<DetailEspace>(modele, "$espaceId-$version") { client.detailEspace(espaceId) }
    var recherche by remember { mutableStateOf("") }
    var trouves by remember { mutableStateOf<List<CollegueEspace>>(emptyList()) }
    var erreurRecherche by remember { mutableStateOf<String?>(null) }
    var role by remember { mutableIntStateOf(0) }
    var aRetirer by remember { mutableStateOf<Pair<String, String>?>(null) }
    var confirmeDepart by remember { mutableStateOf(false) }
    val animateur = detail?.espace?.role == "animateur"
    Fenetre("Membres", fermer) {
        MessageErreur(erreur)
        if (detail == null && erreur == null) Text("Un instant…")
        detail?.membres?.forEach { m ->
            Text("${m.nomAffiche} · ${ROLES.firstOrNull { it.first == m.role }?.second ?: m.role}")
            if (animateur) {
                if (aRetirer?.first == m.personneId) {
                    TextButton(onClick = {
                        aRetirer = null
                        agir("${m.nomAffiche} n'est plus membre.") { client.retirerMembreEspace(espaceId, m.personneId) }
                    }) { Text("Confirmer le retrait") }
                } else {
                    TextButton(onClick = { aRetirer = m.personneId to m.nomAffiche }) { Text("Retirer") }
                }
            }
        }
        if (animateur) {
            OutlinedTextField(value = recherche, onValueChange = { recherche = it }, label = { Text("Nom du collègue à ajouter") }, singleLine = true)
            OutlinedButton(onClick = {
                if (recherche.trim().length >= 2) portee.launch {
                    try {
                        trouves = client.colleguesEspace(recherche)
                        erreurRecherche = if (trouves.isEmpty()) "Aucun collègue trouvé." else null
                    } catch (e: kotlinx.coroutines.CancellationException) {
                        throw e
                    } catch (e: ErreurApi.NonAuthentifie) {
                        modele.sessionPerdue()
                    } catch (e: Exception) {
                        erreurRecherche = e.message ?: "Recherche impossible."
                    }
                }
            }, modifier = Modifier.heightIn(min = 48.dp)) { Text("Chercher") }
            MessageErreur(erreurRecherche)
            TextButton(onClick = { role = (role + 1) % ROLES.size }) { Text("Rôle : ${ROLES[role].second} (toucher pour changer)") }
            trouves.forEach { c ->
                TextButton(onClick = {
                    trouves = emptyList()
                    agir("${c.nomAffiche} est membre.") { client.ajouterMembreEspace(espaceId, c.personneId, ROLES[role].first) }
                }, modifier = Modifier.heightIn(min = 48.dp)) { Text("Ajouter ${c.nomAffiche}") }
            }
        }
        if (detail != null) {
            if (confirmeDepart) {
                TextButton(onClick = quitter) { Text("Confirmer : quitter l'espace") }
            } else {
                TextButton(onClick = { confirmeDepart = true }) { Text("Quitter l'espace") }
            }
        }
    }
}
