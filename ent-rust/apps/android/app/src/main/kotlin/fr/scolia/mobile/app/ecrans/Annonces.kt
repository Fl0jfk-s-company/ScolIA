package fr.scolia.mobile.app.ecrans

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedButton
import androidx.compose.material3.Text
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
import kotlinx.coroutines.launch
import fr.scolia.mobile.app.AppModele
import fr.scolia.mobile.app.ui.Chargeur
import fr.scolia.mobile.app.ui.Ligne
import fr.scolia.mobile.app.ui.MiseAJour
import fr.scolia.mobile.app.ui.Titre
import fr.scolia.mobile.core.Annonces
import fr.scolia.mobile.core.ErreurApi
import fr.scolia.mobile.core.Lecture
import fr.scolia.mobile.core.MODULE_ANNONCES
import fr.scolia.mobile.core.PublicationFil
import fr.scolia.mobile.core.accuserLecture
import fr.scolia.mobile.core.filAnnonces
import fr.scolia.mobile.core.prendreConnaissance

/**
 * Informations de l'établissement (socle 17) : le fil adressé à la personne, puis une information en entier ; l'ouverture
 * pose l'accusé de lecture. Rédiger et publier restent sur le web. Rien en cache hors ligne.
 */
@Composable
fun EcranAnnonces(modele: AppModele) {
    val client = modele.client!!
    var ouverte by rememberSaveable { mutableStateOf<String?>(null) }
    var version by remember { mutableStateOf(0) }
    Column(Modifier.verticalScroll(rememberScrollState()), verticalArrangement = Arrangement.spacedBy(8.dp)) {
        Chargeur("annonces-$version", modele::sessionPerdue, {
            Lecture(Annonces.ordonner(client.filAnnonces()), false, System.currentTimeMillis())
        }) { l, _ ->
            val choisie = l.firstOrNull { it.id == ouverte }
            if (choisie != null) {
                Detail(modele, choisie, retour = { ouverte = null; version++ })
            } else {
                Titre("Informations")
                Text(Annonces.resume(l), Modifier.testTag("annonces-resume"))
                l.forEach { p ->
                    Ligne(p.titre, Annonces.detail(p), modifier = Modifier.heightIn(min = 48.dp).testTag("annonce-${p.id}"))
                    OutlinedButton({ ouverte = p.id }, Modifier.heightIn(min = 48.dp).testTag("annonce-ouvrir-${p.id}")) { Text("Lire") }
                    HorizontalDivider()
                }
            }
        }
    }
}

@Composable
private fun Detail(modele: AppModele, p: PublicationFil, retour: () -> Unit) {
    val client = modele.client!!
    // L'accusé est posé à l'ouverture, une seule fois ; un échec ne bloque pas la lecture.
    LaunchedEffect(p.id) {
        if (!p.lue) {
            try {
                modele.cles.executer("annonce-lue:${p.id}") { k -> client.accuserLecture(p.id, k) }
            } catch (e: ErreurApi.NonAuthentifie) {
                modele.sessionPerdue()
            } catch (e: ErreurApi.AppliTropAncienne) {
                MiseAJour.exiger(e.message)
            } catch (e: kotlinx.coroutines.CancellationException) {
                throw e
            } catch (e: Exception) {
                // Accusé non enregistré : la prochaine ouverture le reposera.
            }
        }
    }
    OutlinedButton(retour, Modifier.heightIn(min = 48.dp).testTag("annonce-retour")) { Text("Retour aux informations") }
    Titre(p.titre)
    Text(Annonces.detail(p).replace(" · non lue", "").replace(" · à accuser", ""), color = MaterialTheme.colorScheme.onSurfaceVariant)
    Text(Annonces.texte(p), Modifier.testTag("annonce-texte"))
    Annonces.libellePrise(p)?.let { Text(it, Modifier.testTag("annonce-prise-etat")) }
    if (Annonces.priseAFaire(p)) PriseDeConnaissance(modele, p, retour)
}

/** Geste explicite : « j'ai pris connaissance » ; horodaté par le serveur, vaut pour cette version seulement. */
@Composable
private fun PriseDeConnaissance(modele: AppModele, p: PublicationFil, fait: () -> Unit) {
    val client = modele.client!!
    val portee = rememberCoroutineScope()
    var envoi by remember(p.id) { mutableStateOf(false) }
    var erreur by remember(p.id) { mutableStateOf<String?>(null) }
    OutlinedButton(
        {
            envoi = true
            erreur = null
            portee.launch {
                try {
                    modele.cles.executer("annonce-prise:${p.id}:${p.version}") { k -> client.prendreConnaissance(p.id, k) }
                    fait()
                } catch (e: ErreurApi.NonAuthentifie) {
                    modele.sessionPerdue()
                } catch (e: ErreurApi.AppliTropAncienne) {
                    MiseAJour.exiger(e.message)
                } catch (e: kotlinx.coroutines.CancellationException) {
                    throw e
                } catch (e: Exception) {
                    erreur = e.message ?: "Prise de connaissance non enregistrée."
                } finally {
                    envoi = false
                }
            }
        },
        Modifier.heightIn(min = 48.dp).testTag("annonce-prendre-connaissance"),
        enabled = !envoi,
    ) { Text("J'ai pris connaissance") }
    erreur?.let { Text(it, color = MaterialTheme.colorScheme.error) }
}

/** Écran du module (registre). */
val ecranAnnonces = EcranDeclare(MODULE_ANNONCES) { m, _, _ -> EcranAnnonces(m) }
