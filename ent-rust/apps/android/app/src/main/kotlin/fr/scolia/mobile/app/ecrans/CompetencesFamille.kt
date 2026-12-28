package fr.scolia.mobile.app.ecrans

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.Button
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.unit.dp
import fr.scolia.mobile.app.AppModele
import fr.scolia.mobile.app.ui.Chargeur
import fr.scolia.mobile.app.ui.Ligne
import fr.scolia.mobile.app.ui.MessageErreur
import fr.scolia.mobile.app.ui.Titre
import fr.scolia.mobile.core.BilansCycle
import fr.scolia.mobile.core.CompetencesFamille
import fr.scolia.mobile.core.ErreurApi
import fr.scolia.mobile.core.Lecture
import fr.scolia.mobile.core.MODULE_COMPETENCES
import fr.scolia.mobile.core.bilanPrendreConnaissance
import fr.scolia.mobile.core.bilansCycle
import fr.scolia.mobile.core.positionnementsEleve
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.launch

/** Compétences de l'enfant (socle 22), en lecture seule : positionnements publiés, du plus récent au plus ancien. */
@Composable
fun EcranCompetences(modele: AppModele) {
    val client = modele.client!!
    Column(Modifier.verticalScroll(rememberScrollState()), verticalArrangement = Arrangement.spacedBy(8.dp)) {
        Titre("Compétences")
        AvecEnfants(modele, "notes") { enfant ->
            Chargeur("competences-${enfant.id}", modele::sessionPerdue, {
                Lecture(CompetencesFamille.ordonner(client.positionnementsEleve(enfant.id)), false, System.currentTimeMillis())
            }) { l, _ ->
                if (l.isEmpty()) Text("Aucun positionnement publié pour ${enfant.prenom}.", Modifier.testTag("competences-vide"))
                l.forEach { p ->
                    Ligne(p.elementLibelle, CompetencesFamille.detail(p), droite = CompetencesFamille.resultat(p), modifier = Modifier.testTag("positionnement-${p.id}"))
                    HorizontalDivider()
                }
            }
            Text(CompetencesFamille.MENTION, color = MaterialTheme.colorScheme.onSurfaceVariant)
            BilansFamille(modele, enfant.id)
        }
    }
}

/** Bilans de fin de cycle arrêtés, avec la prise de connaissance du responsable. */
@Composable
private fun BilansFamille(modele: AppModele, eleveId: String) {
    val client = modele.client!!
    val portee = rememberCoroutineScope()
    var envoi by remember { mutableStateOf(false) }
    var erreur by remember(eleveId) { mutableStateOf<String?>(null) }
    Chargeur("bilans-$eleveId", modele::sessionPerdue, {
        Lecture(client.bilansCycle(eleveId), false, System.currentTimeMillis())
    }) { bilans, recharger ->
        if (bilans.isNotEmpty()) Titre(BilansCycle.TITRE)
        bilans.forEach { b ->
            Text("Cycle ${b.cycle}", style = MaterialTheme.typography.titleSmall)
            b.composantes.forEach { c -> Ligne(BilansCycle.libelleComposante(c.composante), BilansCycle.libelleNiveau(c.niveau)) }
            Text(b.synthese)
            if (b.prisConnaissance) {
                Text(BilansCycle.PRIS, color = MaterialTheme.colorScheme.onSurfaceVariant)
            } else {
                Button(enabled = !envoi, modifier = Modifier.testTag("bilan-connaissance-${b.id}"), onClick = {
                    envoi = true
                    erreur = null
                    portee.launch {
                        try {
                            client.bilanPrendreConnaissance(eleveId, b.id)
                            recharger()
                        } catch (e: ErreurApi.NonAuthentifie) {
                            modele.sessionPerdue()
                        } catch (e: CancellationException) {
                            throw e
                        } catch (e: Exception) {
                            erreur = e.message ?: "La prise de connaissance n'a pas pu être enregistrée."
                        } finally {
                            envoi = false
                        }
                    }
                }) { Text(BilansCycle.BOUTON) }
            }
            HorizontalDivider()
        }
    }
    MessageErreur(erreur)
}

/** Écran du module (registre). */
val ecranCompetences = EcranDeclare(MODULE_COMPETENCES) { m, _, _ -> EcranCompetences(m) }
