package fr.scolia.mobile.core

import kotlin.test.Test
import kotlin.test.assertEquals
import kotlin.test.assertTrue

/** Garde-fou du registre : un module mal déclaré (doublon, ordre ambigu, « Mon compte » pas en dernier) rend ce test rouge. */
class RegistreModulesTest {
    private val modules get() = RegistreModules.declarations.map { it.module }

    @Test
    fun identifiants_et_ordres_d_affichage_uniques() {
        assertEquals(modules.size, modules.map { it.name }.toSet().size, "identifiant de module en double")
        assertEquals(modules.size, modules.map { it.ordre }.toSet().size, "ordre d'affichage en double")
    }

    @Test
    fun accueil_en_tete_et_mon_compte_en_queue() {
        assertEquals(Module.ACCUEIL, modules.minByOrNull { it.ordre })
        assertEquals(Module.PROFIL, modules.maxByOrNull { it.ordre })
    }

    @Test
    fun un_module_sans_regle_n_est_visible_a_personne_par_defaut() {
        val d = declarer(Module("TEST", "Test", 5, "test")) { false }
        assertTrue(!d.visiblePour(ContexteModule(Profil.PERSONNEL, emptyList(), false, emptySet())))
    }
}
