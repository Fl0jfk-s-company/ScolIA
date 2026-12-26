package fr.scolia.mobile.app.ecrans

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.Button
import androidx.compose.material3.FilterChip
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedButton
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.foundation.layout.padding
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.Modifier
import androidx.compose.ui.unit.dp
import fr.scolia.mobile.app.AppModele
import fr.scolia.mobile.app.ui.Chargeur
import fr.scolia.mobile.app.ui.Ligne
import fr.scolia.mobile.app.ui.MessageErreur
import fr.scolia.mobile.app.ui.MiseAJour
import fr.scolia.mobile.app.ui.Titre
import fr.scolia.mobile.app.ui.dateFr
import fr.scolia.mobile.core.EntreeCarnetOrientation
import fr.scolia.mobile.core.EntretienOrientation
import fr.scolia.mobile.core.NouvelleEntreeCarnetBody
import fr.scolia.mobile.core.ErreurApi
import fr.scolia.mobile.core.Lecture
import fr.scolia.mobile.core.Orientation
import fr.scolia.mobile.core.Profil
import fr.scolia.mobile.core.RencontreOrientation
import fr.scolia.mobile.core.carnetOrientation
import fr.scolia.mobile.core.ecrireCarnetOrientation
import fr.scolia.mobile.core.entretiensOrientation
import fr.scolia.mobile.core.rencontresOrientation
import fr.scolia.mobile.core.repondreRencontreOrientation
import kotlinx.coroutines.launch

// Orientation (socle 37) : l'élève, ou la famille pour chacun de ses enfants, suit la rencontre obligatoire (3e, 2de) et
// les entretiens d'orientation. Les points abordés ne sont jamais montrés ; les suites seulement si l'équipe les a partagées.
// Écritures : la famille confirme la date proposée ou la décline avec un motif ; l'élève écrit dans son carnet (le serveur juge). Les fiches de dialogue (vœux, signature, décision) sont en tête. 403 et 404 sans oracle.

private fun <T> directe(v: T): Lecture<T> = Lecture(v, false, System.currentTimeMillis())

private suspend fun <T> sansOracle(vide: T, lire: suspend () -> T): T = try {
    lire()
} catch (e: ErreurApi.Interdit) {
    vide
} catch (e: ErreurApi.Introuvable) {
    vide
}

val ecranOrientation = EcranDeclare(Orientation.MODULE) { m, c, _ ->
    EcranOrientation(m, c.espace.profil, c.me.eleveId)
}

@Composable
fun EcranOrientation(modele: AppModele, profil: Profil, eleveId: String?) {
    Column(Modifier.verticalScroll(rememberScrollState()), verticalArrangement = Arrangement.spacedBy(8.dp)) {
        Titre("Orientation")
        FichesDialogueSection(modele)
        if (profil == Profil.FAMILLE) {
            AvecEnfants(modele) { enfant -> Suivi(modele, profil, enfant.id) }
        } else if (eleveId != null) {
            Suivi(modele, profil, eleveId)
        } else {
            Text("Aucun suivi d'orientation pour ce compte.")
        }
    }
}

@Composable
private fun Suivi(modele: AppModele, profil: Profil, eleve: String) {
    val client = modele.client!!
    var version by remember { mutableIntStateOf(0) }
    Text("Rencontre obligatoire", style = MaterialTheme.typography.titleSmall)
    Chargeur("orientation-rencontres-$eleve-$version", modele::sessionPerdue, { directe(sansOracle<List<RencontreOrientation>>(emptyList()) { client.rencontresOrientation(eleve) }) }) { liste, _ ->
        if (liste.isEmpty()) Text("Aucune rencontre prévue.")
        liste.forEach { r ->
            val quand = r.faiteLe ?: r.prevueLe
            Ligne(Orientation.libelleRencontre(r.etat), listOfNotNull(quand?.let { dateFr(it) }, r.motif?.takeIf { it.isNotBlank() }).joinToString(" — ").ifBlank { null })
            if (Orientation.repondable(r, profil)) ReponseRencontre(modele, r) { version++ }
        }
    }
    Text("Entretiens d'orientation", style = MaterialTheme.typography.titleSmall)
    Chargeur("orientation-entretiens-$eleve", modele::sessionPerdue, { directe(sansOracle<List<EntretienOrientation>>(emptyList()) { client.entretiensOrientation(eleve) }) }) { liste, _ ->
        if (liste.isEmpty()) Text("Aucun entretien.")
        liste.forEach { e ->
            val quand = e.tenuLe ?: e.prevuLe
            Ligne(e.motif, listOfNotNull(quand?.let { dateFr(it) }, e.lieu?.takeIf { it.isNotBlank() }, Orientation.suitesVisibles(e)?.let { "Suites : $it" }).joinToString(" — ").ifBlank { null }, droite = Orientation.libelleEntretien(e.etat))
        }
    }
    Text("Carnet d'orientation", style = MaterialTheme.typography.titleSmall)
    Chargeur("orientation-carnet-$eleve-$version", modele::sessionPerdue, {
        directe(sansOracle<List<EntreeCarnetOrientation>>(emptyList()) { client.carnetOrientation(if (profil == Profil.ELEVE) null else eleve) })
    }) { liste, _ ->
        if (liste.isEmpty()) Text(if (profil == Profil.ELEVE) "Ton carnet est vide." else "Aucune entrée partagée avec la famille.")
        liste.forEach { c ->
            Ligne(c.titre, listOfNotNull(Orientation.libelleNatureCarnet(c.nature), Orientation.libelleVisibiliteCarnet(c.visibilite), c.contenu?.takeIf { it.isNotBlank() }).joinToString(" — "))
            c.commentaires.forEach { Text("« ${it.texte} »", Modifier.padding(start = 8.dp)) }
        }
    }
    if (profil == Profil.ELEVE) NouvelleEntreeCarnet(modele) { version++ }
}

/** Confirmer la date proposée, ou la décliner : le refus demande un motif. Clé d'idempotence par rencontre et par réponse. */
@Composable
private fun ReponseRencontre(modele: AppModele, r: RencontreOrientation, apres: () -> Unit) {
    val client = modele.client!!
    val portee = rememberCoroutineScope()
    var refus by remember { mutableStateOf(false) }
    var motif by remember { mutableStateOf("") }
    var envoi by remember { mutableStateOf(false) }
    var erreur by remember { mutableStateOf<String?>(null) }

    fun gerer(e: Exception) {
        when (e) {
            is ErreurApi.NonAuthentifie -> modele.sessionPerdue()
            is ErreurApi.AppliTropAncienne -> MiseAJour.exiger(e.message)
            is ErreurApi.HorsLigne -> erreur = "Pas de réseau : ta réponse n'est pas partie. Réessaie, elle ne sera pas envoyée deux fois."
            else -> erreur = e.message
        }
    }

    fun envoyer(accepte: Boolean) {
        envoi = true
        erreur = null
        portee.launch {
            try {
                modele.cles.executer("orientation-rencontre:${r.id}:${if (accepte) "oui" else "non"}") { k ->
                    client.repondreRencontreOrientation(r.id, accepte, if (accepte) null else motif, k)
                }
                apres()
            } catch (x: kotlinx.coroutines.CancellationException) {
                throw x
            } catch (x: Exception) {
                gerer(x)
            } finally {
                envoi = false
            }
        }
    }

    MessageErreur(erreur)
    Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
        Button(onClick = { envoyer(true) }, enabled = !envoi, modifier = Modifier.heightIn(min = 48.dp).testTag("orientation-oui-${r.id}")) { Text("Je confirme") }
        OutlinedButton(onClick = { refus = !refus }, enabled = !envoi, modifier = Modifier.heightIn(min = 48.dp).testTag("orientation-non-${r.id}")) { Text("Cette date ne convient pas") }
    }
    if (refus) {
        OutlinedTextField(
            value = motif, onValueChange = { motif = it }, label = { Text("Pourquoi (obligatoire)") },
            modifier = Modifier.fillMaxWidth().testTag("orientation-motif-${r.id}"),
        )
        Button(onClick = { envoyer(false) }, enabled = !envoi && Orientation.motifValide(motif), modifier = Modifier.heightIn(min = 48.dp).testTag("orientation-refus-${r.id}")) { Text("Envoyer mon refus") }
    }
}

/** L'élève écrit dans son carnet : nature, visibilité (prérégler « équipe »), titre, contenu. Clé d'idempotence par saisie. */
@Composable
private fun NouvelleEntreeCarnet(modele: AppModele, apres: () -> Unit) {
    val client = modele.client!!
    val portee = rememberCoroutineScope()
    var nature by remember { mutableStateOf("reflexion") }
    var visibilite by remember { mutableStateOf("partagee_equipe") }
    var titre by remember { mutableStateOf("") }
    var contenu by remember { mutableStateOf("") }
    var envoi by remember { mutableStateOf(false) }
    var erreur by remember { mutableStateOf<String?>(null) }

    Text("Ajouter à mon carnet", style = MaterialTheme.typography.titleSmall)
    MessageErreur(erreur)
    Orientation.NATURES_CARNET.forEach { (code, libelle) ->
        FilterChip(selected = nature == code, onClick = { nature = code }, label = { Text(libelle) }, modifier = Modifier.heightIn(min = 48.dp).testTag("carnet-nature-$code"))
    }
    OutlinedTextField(value = titre, onValueChange = { titre = it }, label = { Text("Titre") }, modifier = Modifier.fillMaxWidth().testTag("carnet-titre"))
    OutlinedTextField(value = contenu, onValueChange = { contenu = it }, label = { Text("Ce que je veux noter (facultatif)") }, modifier = Modifier.fillMaxWidth().testTag("carnet-contenu"))
    Text("Visible par")
    Orientation.VISIBILITES_CARNET.forEach { (code, libelle) ->
        FilterChip(selected = visibilite == code, onClick = { visibilite = code }, label = { Text(libelle) }, modifier = Modifier.heightIn(min = 48.dp).testTag("carnet-visibilite-$code"))
    }
    Button(
        onClick = {
            val corps = NouvelleEntreeCarnetBody(nature, titre.trim(), contenu.trim().ifEmpty { null }, visibilite)
            envoi = true
            erreur = null
            portee.launch {
                try {
                    modele.cles.executer("orientation-carnet:$nature:$visibilite:${corps.titre}:${corps.contenu ?: ""}") { k -> client.ecrireCarnetOrientation(corps, k) }
                    titre = ""
                    contenu = ""
                    apres()
                } catch (x: kotlinx.coroutines.CancellationException) {
                    throw x
                } catch (x: Exception) {
                    when (x) {
                        is ErreurApi.NonAuthentifie -> modele.sessionPerdue()
                        is ErreurApi.AppliTropAncienne -> MiseAJour.exiger(x.message)
                        is ErreurApi.HorsLigne -> erreur = "Pas de réseau : ton entrée n'est pas partie. Réessaie, elle ne sera pas enregistrée deux fois."
                        else -> erreur = x.message
                    }
                } finally {
                    envoi = false
                }
            }
        },
        enabled = !envoi && Orientation.entreeValide(titre, contenu),
        modifier = Modifier.heightIn(min = 48.dp).testTag("carnet-envoyer"),
    ) { Text("Ajouter") }
}
