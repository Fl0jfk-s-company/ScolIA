package fr.scolia.mobile.app.ecrans

import androidx.activity.compose.BackHandler
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedButton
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
import androidx.compose.ui.draw.rotate
import androidx.compose.ui.platform.LocalUriHandler
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.semantics.LiveRegionMode
import androidx.compose.ui.semantics.clearAndSetSemantics
import androidx.compose.ui.semantics.liveRegion
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.unit.dp
import androidx.fragment.app.FragmentActivity
import fr.scolia.mobile.app.ActiviteCourante
import fr.scolia.mobile.app.AppModele
import fr.scolia.mobile.app.securite.Verrou
import fr.scolia.mobile.app.ui.Ligne
import fr.scolia.mobile.app.ui.MessageErreur
import fr.scolia.mobile.app.ui.MiseAJour
import fr.scolia.mobile.app.ui.Titre
import fr.scolia.mobile.core.ErreurApi
import fr.scolia.mobile.core.FicheSecours
import fr.scolia.mobile.core.FichesSecours
import fr.scolia.mobile.core.FichesSecoursRegles
import fr.scolia.mobile.core.JoignableSante
import fr.scolia.mobile.core.QuiAppeler
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch

// Santé (socle 34, SAN-223) : fiches d'urgence hors ligne d'une sortie, pour l'encadrant. Rien n'est ajouté à la réponse du
// serveur ; filigrane nominatif ; captures bloquées par `FLAG_SECURE` (MainActivity) ; effacement : voir `CoffreFichesSecours`.

/** Bouton de remise (tracée par le serveur) : sur un geste explicite seulement. */
@Composable
fun TelechargerFichesSecours(modele: AppModele, sortieId: String) {
    val portee = rememberCoroutineScope()
    var message by remember(sortieId) { mutableStateOf<String?>(null) }
    var occupe by remember(sortieId) { mutableStateOf(false) }
    OutlinedButton(
        onClick = {
            occupe = true
            message = null
            portee.launch {
                try {
                    message = if (modele.telechargerFiches(sortieId)) {
                        "Fiches gardées sur ce téléphone."
                    } else {
                        "Aucune fiche gardée : la sortie est terminée depuis trop longtemps."
                    }
                } catch (e: CancellationException) {
                    throw e
                } catch (e: ErreurApi.NonAuthentifie) {
                    modele.sessionPerdue()
                } catch (e: ErreurApi.AppliTropAncienne) {
                    MiseAJour.exiger(e.message)
                } catch (e: ErreurApi.HorsLigne) {
                    message = "Pas de réseau : les fiches se téléchargent avant de perdre la connexion."
                } catch (e: Exception) {
                    message = e.message
                    // Volet clos, sortie passée, encadrement retiré : ce qui est gardé est revérifié.
                    modele.verifierFiches()
                } finally {
                    occupe = false
                }
            }
        },
        enabled = !occupe,
        modifier = Modifier.fillMaxWidth().heightIn(min = 48.dp).testTag("fiches-telecharger-$sortieId"),
    ) { Text("Garder les fiches d'urgence (hors ligne)") }
    message?.let { Text(it, modifier = Modifier.semantics { liveRegion = LiveRegionMode.Polite }) }
}

/** Les sorties dont les fiches sont sur le téléphone ; rien quand il n'y en a pas. */
@Composable
fun FichesSecoursGardees(modele: AppModele) {
    var tic by remember { mutableIntStateOf(0) }
    var ouverte by remember { mutableStateOf<String?>(null) }
    // L'heure d'effacement s'applique aussi pendant que l'écran est ouvert.
    LaunchedEffect(Unit) {
        while (true) {
            delay(30_000)
            tic++
        }
    }
    val sorties = remember(modele.versionFiches, tic) { modele.coffreFiches.liste(modele.prefixeFiches()) }
    if (sorties.isEmpty()) return
    Titre("Fiches d'urgence sur ce téléphone")
    Text(FichesSecoursRegles.MENTION, style = MaterialTheme.typography.bodySmall)
    sorties.forEach { s ->
        OutlinedButton(
            onClick = { ouverte = if (ouverte == s.sortieId) null else s.sortieId },
            modifier = Modifier.fillMaxWidth().heightIn(min = 48.dp).testTag("fiches-ouvrir-${s.sortieId}"),
        ) { Text(if (ouverte == s.sortieId) "Fermer : ${s.titre}" else "Ouvrir : ${s.titre}") }
        Text("Effacées le ${FichesSecoursRegles.dateHeure(s.effaceMs)}", style = MaterialTheme.typography.bodySmall)
        if (ouverte == s.sortieId) {
            val f = remember(modele.versionFiches, tic, s.sortieId) { modele.coffreFiches.lire(s.sortieId) }
            if (f != null) ContenuFichesSecours(f)
            TextButton(onClick = { ouverte = null; modele.effacerFiches(s.sortieId) }, modifier = Modifier.heightIn(min = 48.dp)) {
                Text("Effacer de ce téléphone")
            }
        }
    }
    HorizontalDivider()
}

/** Sur l'écran de connexion : accès sans session quand le réseau manque, derrière le verrou de l'appareil. */
@Composable
fun AccesFichesSecours(modele: AppModele) {
    val presentes = remember(modele.versionFiches, modele.actif) { modele.coffreFiches.liste(modele.prefixeFiches()).isNotEmpty() }
    if (!presentes) return
    val portee = rememberCoroutineScope()
    OutlinedButton(
        onClick = {
            portee.launch {
                val v = Verrou(ActiviteCourante.exiger() as FragmentActivity)
                val ouvert = when (v.etat()) {
                    Verrou.Etat.DISPONIBLE -> v.deverrouiller()
                    // Données de santé sans session : sans verrou sur l'appareil, rien ne s'ouvre.
                    Verrou.Etat.AUCUN_VERROU_CONFIGURE -> false
                    Verrou.Etat.INDISPONIBLE -> false
                }
                if (ouvert) modele.fichesHorsSession = true
            }
        },
        modifier = Modifier.fillMaxWidth().heightIn(min = 48.dp).testTag("fiches-hors-session"),
    ) { Text("Fiches d'urgence gardées (sans réseau)") }
}

@Composable
fun FichesSecoursHorsSession(modele: AppModele) {
    BackHandler { modele.fichesHorsSession = false }
    TextButton(onClick = { modele.fichesHorsSession = false }, modifier = Modifier.heightIn(min = 48.dp)) { Text("Retour") }
    MessageErreur(modele.erreur)
    FichesSecoursGardees(modele)
    if (remember(modele.versionFiches) { modele.coffreFiches.liste(modele.prefixeFiches()).isEmpty() }) Text("Aucune fiche sur ce téléphone.")
}

@Composable
private fun ContenuFichesSecours(f: FichesSecours) {
    val filigrane = f.fiches.firstOrNull()?.filigrane.orEmpty()
    Box {
        Column(verticalArrangement = Arrangement.spacedBy(6.dp)) {
            f.notePays?.let { Text(it, color = MaterialTheme.colorScheme.error) }
            f.numerosPays?.let { n ->
                Text("${n.pays} : urgences")
                NumeroAppelable(n.general)
                n.services.forEach { s -> if (s.size == 2) NumeroAppelable(s[1], s[0]) }
            }
            if (f.fiches.isEmpty()) Text("Aucun participant.")
            f.fiches.forEach { FicheDUnEleve(it) }
        }
        // Filigrane nominatif, au-dessus du contenu, sans capter les gestes ni être lu par TalkBack.
        Column(Modifier.matchParentSize().clearAndSetSemantics { }, verticalArrangement = Arrangement.SpaceEvenly) {
            repeat(maxOf(3, f.fiches.size * 2)) {
                Text(
                    filigrane,
                    modifier = Modifier.fillMaxWidth().rotate(-20f),
                    textAlign = TextAlign.Center,
                    color = MaterialTheme.colorScheme.onSurface.copy(alpha = 0.12f),
                )
            }
        }
    }
}

@Composable
private fun NumeroAppelable(numero: String, libelle: String = "") {
    val liens = LocalUriHandler.current
    TextButton(onClick = { runCatching { liens.openUri(QuiAppeler.lienTel(numero)) } }, modifier = Modifier.heightIn(min = 48.dp)) {
        Text(if (libelle.isBlank()) numero else "$libelle : $numero")
    }
}

@Composable
private fun PersonneAJoindre(j: JoignableSante) {
    Ligne(j.nom, j.relation, if (j.peutRecuperer) "Peut le récupérer" else null)
    listOfNotNull(j.telephone, j.telephone2).filter { it.isNotBlank() }.forEach { NumeroAppelable(it) }
}

@Composable
private fun FicheDUnEleve(f: FicheSecours) {
    Column(Modifier.padding(vertical = 8.dp), verticalArrangement = Arrangement.spacedBy(4.dp)) {
        Titre("${f.prenom} ${f.nom}" + (f.classe?.let { " · $it" } ?: ""))
        Text(f.filigrane, style = MaterialTheme.typography.bodySmall)
        f.dateNaissance?.let { Text("Né(e) le ${dateCourte(it)}") }
        listOfNotNull(f.consigneDirection, f.soinsSuspendus).forEach { Text(it, color = MaterialTheme.colorScheme.error) }
        f.consignes.forEach { Text("• ${it.libelle}") }
        f.conduiteATenir?.let { Text(it) }
        f.trousses.forEach { t ->
            Text("Trousse : ${t.lieu}" + (if (t.porteeParEleve) " (portée par l'élève)" else "") + " · ${t.conservation} · ${t.etat}" + (t.peremption?.let { " · péremption ${dateCourte(it)}" } ?: ""))
        }
        if (f.adultesFormes.isNotEmpty()) Text("Adultes formés au geste : " + f.adultesFormes.joinToString(", "))
        Text("À joindre", style = MaterialTheme.typography.titleSmall)
        if (f.joignables.isEmpty()) Text("Aucune personne à joindre.")
        f.joignables.forEach { PersonneAJoindre(it) }
        Text("Urgences", style = MaterialTheme.typography.titleSmall)
        f.numeros.forEach { NumeroAppelable(it.numero, it.libelle) }
        if (f.consigneGenerale.isNotBlank()) Text(f.consigneGenerale, style = MaterialTheme.typography.bodySmall)
        HorizontalDivider()
    }
}

/** `2014-03-05` devient `05/03/2014`. */
private fun dateCourte(iso: String): String = if (iso.length >= 10) "${iso.substring(8, 10)}/${iso.substring(5, 7)}/${iso.substring(0, 4)}" else iso
