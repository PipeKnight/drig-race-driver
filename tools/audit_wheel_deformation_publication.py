"""Current-file complete-buffer audit sharing the unchanged publication audit."""
import sys
from pathlib import Path
sys.path.insert(0, str(Path(__file__).resolve().parent))  # `py -I` leaves the script folder off sys.path
import validate_wheel_deformation_publication as validation
import audit_deformation_publication as common
if __name__=='__main__':
    validation.configure();common.main()
