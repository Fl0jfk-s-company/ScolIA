package fr.scolia.mobile.core

import kotlinx.coroutines.runBlocking
import kotlin.test.Test

class EleveIntrouvableTest {
    private val eleve = "00000000-0000-0000-0000-000000000007"
    private val id = "00000000-0000-0000-0000-00000000001f"

    @Test
    fun contrat() = runBlocking {
        ContratModule.verifier(
            "eleve_introuvable",
            mapOf(
                "liste" to { c -> c.recherchesEleves() },
                "detail" to { c -> c.rechercheEleve(id) },
                "ouvrir" to { c -> c.ouvrirRecherche(RechercheOuverture(eleve, "portail")) },
                "etape" to { c -> c.noterEtapeRecherche(id, EtapeSaisie("verifier_appel", "")) },
                "clore" to { c -> c.cloreRecherche(id, ClotureRecherche("retrouve", "Au CDI.")) },
            ),
        )
        ContratModule.verifier(
            "sortie_demande",
            mapOf(
                "liste" to { c -> c.demandesSortie(eleve) },
                "demander" to { c -> c.demanderSortie(eleve, DemandeSortieBody("2027-03-09", "midi", "Rendez-vous médical")) },
            ),
        )
    }
}
